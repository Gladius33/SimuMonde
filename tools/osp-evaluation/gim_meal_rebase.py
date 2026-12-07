"""Align only the known stock oral event to a numerical warm frontier."""
from dataclasses import dataclass
import math
import re
import xml.etree.ElementTree as ET

from gim_sealed_reference import OBSERVERS, POINTS, PROTOCOL, require, unique
from gim_warm_state import FLOOR, NATIVE_END, TOLERANCE, WARM, Plan, seed

PRE_EVENT_EPS = 1e-7
MODEL_EFFECT_EPS = 1e-5


@dataclass(frozen=True)
class Pair:
    continuous_reference: bytes
    continuous_event: bytes
    warm_reference: bytes
    warm_event: bytes


def _set_token(raw,ident,path,old,new):
    p=rb'<P(?=[^>]*\bid="'+str(ident).encode("ascii")+rb'")[^>]*>'
    hits=list(re.finditer(p,raw))
    require(len(hits)==1)
    item=hits[0]
    tag=item[0]
    require(b'path="'+path.encode("ascii")+b'"' in tag and b'formulaId=' not in tag)
    from_value=b'value="'+str(old).encode("ascii")+b'"'
    new_value=b'value="'+str(new).encode("ascii")+b'"'
    require(tag.count(from_value)==1)
    return raw[:item.start()]+tag.replace(from_value,new_value)+raw[item.end():]


def ensure_event(raw,active,start):
    nodes=unique(ET.fromstring(raw).findall("{*}ParameterList/{*}P"))
    flags={i:p for i,p in nodes.items() if p.get("path","").endswith("|ProtocolSchemaItem|Active")}
    require(len(flags)==17 and flags["28245"].get("path")==PROTOCOL+"Active")
    require(all(p.get("formulaId") is None
                and p.get("value")==("1" if active and i=="28245" else "0") for i,p in flags.items()))
    m=nodes["28244"]
    require(m.get("path")==PROTOCOL+"Start time" and m.get("unit")=="min"
            and m.get("formulaId") is None and m.get("value")==str(start))


def _event(raw,minute):
    require(minute in (0,WARM))
    ensure_event(raw,False,0)
    changed=_set_token(raw,28245,PROTOCOL+"Active",0,1)
    if minute:
        changed=_set_token(changed,28244,PROTOCOL+"Start time",0,minute)
    ensure_event(changed,True,minute)
    return changed


def _output_horizon(raw):
    for a,b in ((b'<EndTime>300</EndTime>',b'<EndTime>1300</EndTime>'),
                (b'<NumberOfTimePoints>301</NumberOfTimePoints>',b'<NumberOfTimePoints>1301</NumberOfTimePoints>')):
        require(raw.count(a)==1)
        raw=raw.replace(a,b)
    return raw


def paired(plan,states):
    require(type(plan) is Plan)
    restarted=seed(plan,states)
    ensure_event(plan.source,False,0)
    return Pair(_output_horizon(plan.source),_output_horizon(_event(plan.source,WARM)),
                restarted,_event(restarted,0))


def compare_four(continuous_control,continuous_stimulus,warm_control,warm_stimulus):
    for cols,n in ((continuous_control,NATIVE_END+1),(continuous_stimulus,NATIVE_END+1),
                   (warm_control,POINTS),(warm_stimulus,POINTS)):
        require(set(cols)==set(OBSERVERS) and all(len(v)==n and
            all(type(x) in (float,int) and math.isfinite(x) and x>=0 for x in v) for v in cols.values()))
    out={}
    for k in OBSERVERS:
        c,b,d,m=(cols[k] for cols in (continuous_control,continuous_stimulus,warm_control,warm_stimulus))
        raw_control,raw_meal=c[WARM:],b[WARM:]
        pre_diffs=sum(not math.isclose(x,y,rel_tol=PRE_EVENT_EPS,abs_tol=FLOOR)
                      for x,y in zip(c[:WARM],b[:WARM],strict=True))
        worst_baseline=max(abs(x-y)/max(abs(y),FLOOR) for x,y in zip(d,raw_control,strict=True))
        worst_response=max(abs(x-y)/max(abs(y),FLOOR) for x,y in zip(m,raw_meal,strict=True))
        model_effects=sum(not math.isclose(x,y,rel_tol=MODEL_EFFECT_EPS,abs_tol=FLOOR)
                          for x,y in zip(m,d,strict=True))
        response_match=all(abs(x-y)<=FLOOR+TOLERANCE*abs(y) for x,y in zip(m,raw_meal,strict=True))
        control_match=all(abs(x-y)<=FLOOR+TOLERANCE*abs(y) for x,y in zip(d,raw_control,strict=True))
        out[k]={
            "points":POINTS,"match_at_rebased_origin":m[0]==d[0],
            "pre_event_model_difference_points":pre_diffs,
            "changed_points_after_relative_meal":model_effects,
            "control_max_fractional_error":worst_baseline,
            "meal_max_fractional_error":worst_response,
            "control_in_band":control_match,"meal_in_band":response_match,
        }
    check=all(r["pre_event_model_difference_points"]==0 and r["match_at_rebased_origin"]
              and r["control_in_band"] and r["meal_in_band"] and r["changed_points_after_relative_meal"]>0
              for r in out.values())
    return {"observables":out,"warm_minute":WARM,"relative_observer_error_tolerance":TOLERANCE,
            "numerical_meal_restart_comparison_passed":check,
            "status":"within-prespecified-band" if check else "rejected-numerical-comparison"}
