"""Private in-process snapshot evidence for one fictional respiratory window."""
from dataclasses import dataclass
import math
import struct

from oxygen_cycle_matrix import offset
from receipt_traces import COPD_WINDOW_ARMS, numeric
from study_inputs import copd_window_request, require

SIGNALS = ("native-clock-s", "heart-per-min", "respiratory-per-min", "tidal-ml",
           "resistance-cmh2o-sec-per-l", "oxygen-fraction")
ARMS = tuple(x.decode("ascii") for x in COPD_WINDOW_ARMS)


@dataclass(frozen=True)
class Plan:
    profile: tuple
    initial: tuple
    event_shape: tuple
    event: int
    on: int
    cut: int
    off: int
    grid: tuple

    def native_arguments(self, arm):
        require(arm in ARMS, "unknown fixed fictional window arm")
        return (*self.profile, "event", str(self.event), *self.initial, *self.event_shape,
                str(self.on), str(self.off), arm, str(self.cut), *map(str, self.grid))


def prepare(raw, checkpoint):
    event, on, off, grid = copd_window_request(raw)
    cut = offset(checkpoint)
    require(on < cut < off and cut in grid and sum(t > cut for t in grid) >= 2,
            "audit needs an interior sampled checkpoint and two later observations")
    lines = raw.decode("ascii").splitlines()
    _, sex, *profile = lines[1].split("\t")
    values = {row[1]: row[2] for line in lines[3:] if (row := line.split("\t"))[0] == "parameter"}
    decimal = lambda token: format(float(token), ".17g")
    names = ("bronchitis", "left", "right")
    return Plan((sex, *map(decimal, profile)), *(tuple(decimal(values[phase+"-"+n]) for n in names)
                for phase in ("initial", "event")), event, on, cut, off, tuple(grid))


def read_trace(raw, plan, arm, revision):
    """Match every witness to this recipe, including samples before actions."""
    require(isinstance(raw,bytes) and 0 < len(raw) <= 16384 and raw.isascii()
            and raw.endswith(b"\n") and b"\r" not in raw and arm in ARMS,
            "invalid private support-window result")
    require(revision in ("", "5e29e5b"), "unsupported native layout")
    lines = [line.split("\t") for line in raw[:-1].decode("ascii").split("\n")]
    h, *body, done = lines
    expected = ["simumonde-native-copd-private-support-replay-v1","pulse-4.4.0","4.4.0",
                revision,"event",str(plan.event),"20",str(len(plan.grid))]
    require(len(h)==19 and h[:8]==expected
            and tuple(numeric(x.encode()) for x in h[8:14])==tuple(map(float,plan.initial+plan.event_shape))
            and h[14:]==["sample-before-exacerbation",str(plan.on),str(plan.off),arm,str(plan.cut)],
            "private support-window result does not match the request or engine")
    finished = "no-support-window" if arm == ARMS[0] else "selection-observed-start-and-withdrawal"
    require(done==["complete",str(plan.grid[-1]),"sample-before-exacerbation",finished],
            "private support-window result did not complete")
    sequence = []
    active = {}
    for t in plan.grid:
        active[t] = arm if plan.on < t <= plan.off else ARMS[0]
        sequence.extend((kind,t) for kind in ("observation","oxygen","selection"))
        if t==plan.cut:
            sequence.append(("checkpoint",t))
        if t>=plan.cut:
            sequence.extend((kind,t) for kind in ("restored","restored-oxygen","restored-selection"))
        for kind,boundary in (("support",plan.on),("withdraw",plan.off),("event",plan.event)):
            if t==boundary:
                sequence.append((kind,t))
    require(len(body)==len(sequence) and all(row[:2]==[kind,str(t)] for row,(kind,t) in zip(body,sequence)),
            "private result records are missing, extra or out of order")
    rows = {kind:{} for kind in ("observation","oxygen","restored","restored-oxygen")}
    for (_,_,*fields),(kind,t) in zip(body,sequence,strict=True):
        if kind in rows:
            sizes = 5 if kind in ("observation","restored") else 1
            require(len(fields)==sizes,"wrong private observation width")
            values=tuple(numeric(v.encode()) for v in fields)
            require(all(v>=0 for v in values) and (values[1]>0 if sizes==5 else values[0]<=1),
                    "invalid private native observation")
            rows[kind][t]=values
        elif kind=="checkpoint":
            require(len(fields)==1 and fields[0].isdigit() and len(fields[0])<=7
                    and 0<int(fields[0])<=8*1024*1024, "invalid private checkpoint length")
        else:
            want = ("applied" if kind=="event" else arm if kind in ("support","withdraw") else active[t])
            require(fields==[want],"private native action witness does not match the selected window")
    original=[rows["observation"][t]+rows["oxygen"][t] for t in plan.grid]
    suffix=tuple(t for t in plan.grid if t>=plan.cut)
    restored=[rows["restored"][t]+rows["restored-oxygen"][t] for t in suffix]
    start=original[0][0]
    require(all(abs((row[0]-start)-t/1000)<=1e-8 for t,row in zip(plan.grid,original,strict=True)),
            "private source observation clock is not aligned")
    prior=original[plan.grid.index(plan.cut):]
    require(all(struct.pack(">d",a[0])==struct.pack(">d",b[0]) for a,b in zip(prior,restored,strict=True)),
            "private restored observation clock differs")
    return original, restored


def measured_differences(reference, comparison, grid):
    require(len(reference)==len(comparison)==len(grid), "missing paired native observation")
    require(all(len(left)==len(right)==len(SIGNALS) for left,right in zip(reference,comparison,strict=True)),
            "missing paired native signal")
    found = {}
    for i,channel in enumerate(SIGNALS):
        changes=[(t,abs(l[i]-r[i])) for t,l,r in zip(grid,reference,comparison,strict=True)
                 if struct.pack(">d",l[i])!=struct.pack(">d",r[i])]
        if changes:
            found[channel]={"first_ms":changes[0][0],"count":len(changes),
                            "max_abs":max(error for _,error in changes)}
    return found
