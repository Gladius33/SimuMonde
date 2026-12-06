"""Validate authored fictional exercise results independently for each engine."""
import math
import struct

from quiet_pair_contract import (
    INTEGER, PAIR, PLAN, PROVIDERS, READY, REQUEST_CAP,
    expected_revision, real, rows, split_pair,
)
from study_inputs import require

MODEL = b"model\tshared-exercise-v1"
SCHEMA = b"simumonde-api-exercise-model-course-v1"
BOUNDARY = b"boundary-observed-before-control"
REFERENCE = b"comparison\twithin-provider-reference\tno-model-state-sharing"
FRAME_LIMIT = 8192


def offset(raw):
    require(INTEGER.fullmatch(raw), "invalid exercise clock token")
    at = int(raw)
    require(at <= 60000 and at%100 == 0, "exercise offset outside supported grid")
    return at


def plan(body):
    fields = rows(body, REQUEST_CAP)
    require(10 <= len(fields) <= 22 and fields[0] == PLAN and fields[2] == MODEL,
            "unsupported exercise paired request")
    profile = fields[1].split(b"\t")
    require(len(profile) == 5 and profile[0] == b"profile" and profile[1] in (b"male",b"female"),
            "expected one bounded fictional profile")
    for value, (lower, upper) in zip(profile[2:],((18,65),(1,2.5),(30,200)),strict=True):
        real(value, lower, upper)
    params = {}
    for line in fields[3:6]:
        key = line.split(b"\t")
        require(len(key) == 3 and key[0] == b"parameter" and key[1] not in params,
                "invalid or repeated exercise parameter")
        params[key[1]] = key[2]
    require(set(params) == {b"onset-ms",b"withdrawal-ms",b"exercise-level"},
            "expected only normalized exercise model parameters")
    onset, stop = (offset(params[key]) for key in (b"onset-ms",b"withdrawal-ms"))
    level = real(params[b"exercise-level"],0.0,0.3)
    grid = []
    for line in fields[6:]:
        item = line.split(b"\t")
        require(len(item) == 2 and item[0] == b"sample-ms", "invalid exercise sample row")
        at = offset(item[1])
        require(at > grid[-1] if grid else at == 0, "exercise grid is not strictly increasing")
        grid.append(at)
    require(level > 0.0 and 0 < onset < stop < grid[-1] and onset in grid and stop in grid,
            "onset and withdrawal must occur on the authored sampled clock")
    return (tuple(grid),onset,stop,level)


def check_ready(body):
    for provider, child in split_pair(body, READY).items():
        require(child == (b"simumonde-native-study-readiness-v1\t"+provider+
                          b"\texercise-model-course\texercise-course\tnative-contract-verified\tno-model-executed\n"),
                "both independent optional exercise drivers must be verified")


def check_trace(body, specification, provider):
    grid, onset, stop, level = specification
    lines = rows(body, FRAME_LIMIT)
    h = lines[0].split(b"\t")
    require(len(h) == 10 and h[:2] == [SCHEMA,provider] and
            h[3:5] == [str(onset).encode(),str(stop).encode()] and
            real(h[5],0.0,0.3) == level and INTEGER.fullmatch(h[6]) and
            h[7:] == [str(len(grid)).encode(),BOUNDARY,b"clinical-use-unsupported"],
            "unbound exercise result header or scope")
    step = int(h[6])
    require(step > 0 and 100 % step == 0 and all(at%step == 0 for at in grid),
            "unexpected native exercise step")
    revision = expected_revision(provider,h[2])
    require(len(lines) == 2+3*len(grid) and lines[1] == REFERENCE,
            "exercise requires two separate complete arms and within-provider differences")
    deltas = []
    for at,line in zip(grid,lines[2:2+len(grid)],strict=True):
        values = line.split(b"\t")
        require(len(values) == 5 and values[:2] == [b"model-difference",str(at).encode()],
                "unbound within-provider difference")
        deltas.append(tuple(real(x,-math.inf) for x in values[2:]))
    arms=[]
    for arm_idx, arm in enumerate((b"reference",b"exercise"),1):
        start = 2+arm_idx*len(grid)
        current=[]
        origin=None
        for at,line in zip(grid,lines[start:start+len(grid)],strict=True):
            values=line.split(b"\t")
            require(len(values) == 7 and values[:3] == [b"observation",arm,str(at).encode()],
                    "wrong exercise branch or time index")
            clock, *measured = (real(x) for x in values[3:])
            origin = clock if origin is None else origin
            require(abs((clock-origin)-at/1000.0) <= 1e-8 and all(x>0.0 for x in measured),
                    "wrong elapsed model clock or invalid outputs")
            current.append(tuple(measured))
        arms.append(current)
    changed=0
    for at, left, right, reported in zip(grid,*arms,deltas,strict=True):
        expected = tuple(b-a for a,b in zip(left,right,strict=True))
        require(struct.pack("!3d",*expected) == struct.pack("!3d",*reported),
                "within-provider difference does not match the two separate observations")
        nonzero = any(x!=0.0 for x in expected)
        require(not nonzero or at > onset, "exercise response reported before the action boundary")
        changed += nonzero
    return revision,changed


def check_pair(request, body):
    specification=plan(request)
    frames=split_pair(body,PAIR,FRAME_LIMIT)
    evidence={p.decode():check_trace(frames[p],specification,p) for p in PROVIDERS}
    return {"sample_pairs":len(specification[0]),"provider_revisions":{p:q[0] for p,q in evidence.items()},
            "within_provider_nonzero_samples":{p:q[1] for p,q in evidence.items()}}
