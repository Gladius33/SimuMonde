"""Bounded identity checks and private input snapshots for training-study replay."""
import base64
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import signal
import stat
import subprocess
import threading
import time
from queue import Empty, Queue

REVISION = "5e29e5b13710a08cec90874be7d36ecb192ebcda"
WORKBOOK_SHA = "a87b41c3a7cf68a597ed117c492bc3f9c46abcd91fa42c8df99597f99838c185"
MANIFEST = "technical-data-manifest.json"
REQUEST_LIMIT = 32768
RECEIPT_LIMIT = 131072
BATCH_REQUEST_LIMIT = 180000
BATCH_RECEIPT_LIMIT = 524288
BATCH_SCHEMA = b"simumonde-fictional-study-batch-v1"
BATCH_ID = re.compile(rb"[a-z][a-z0-9-]{0,31}")
MAX_ASSET = 2 * 1024 * 1024
MAX_BUNDLE = 32 * 1024 * 1024
MAX_BINARY = 128 * 1024 * 1024
SCHEMA = b"simumonde-synthetic-airway-support-set-v1\n"
SHA_RE = re.compile(r"[0-9a-f]{64}")
PATH_COMPONENT = re.compile(r"[A-Za-z0-9_.-]+")


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def read_regular(path, limit):
    details = path.lstat()
    require(stat.S_ISREG(details.st_mode) and details.st_size <= limit, "invalid input file")
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    require(0 < len(raw) <= limit, "empty or oversized input file")
    return raw


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "duplicate JSON key")
        out[key] = value
    return out


NEUTRAL_SCHEMA = b"simumonde-fictional-experiment-v1"
CARDIO_MODEL = b"cardio-renal-pulmonary-v1"
CARDIO_RESULT = b"simumonde-cardio-renal-pulmonary-result-v1"
CARDIO_PRESET_MODEL = b"cardio-renal-preset-v1"
CARDIO_PRESET_RESULT = b"simumonde-cardio-renal-preset-result-v1"
COPD_WINDOW_MODEL = b"copd-support-window-v1"
COPD_WINDOW_RESULT = b"simumonde-api-copd-support-window-v1"
COPD_WINDOW_PARAMETERS = (
    b"initial-bronchitis", b"initial-left", b"initial-right",
    b"event-bronchitis", b"event-left", b"event-right",
    b"at-ms", b"support-ms", b"withdrawal-ms",
)

CARDIO_FIELDS = (
    (b"oxygen-saturation", b"fraction"),
    (b"arterial-oxygen-partial-pressure", b"mmHg"),
    (b"arterial-carbon-dioxide-partial-pressure", b"mmHg"),
    (b"cardiac-output", b"L/min"),
    (b"pulmonary-ventilation", b"L/min"),
    (b"mean-arterial-pressure", b"mmHg"),
    (b"renal-blood-flow", b"mL/min"),
    (b"native-glomerular-net-path-flow", b"mL/min"),
    (b"native-averaged-ureter-path-flow", b"mL/min"),
)
CARDIO_PARAMETERS = (
    b"pulmonary-coefficient", b"left-renal-coefficient", b"right-renal-coefficient",
    b"onset-ms", b"withdrawal-ms", b"exercise-level",
)
STUDY_MODELS = {
    CARDIO_MODEL: CARDIO_RESULT,
    CARDIO_PRESET_MODEL: CARDIO_PRESET_RESULT,
    b"inhaled-exposure-study-v1": b"simumonde-api-inhaled-exposure-v1",
    b"pulmonary-shunt-window-v1": b"simumonde-api-shunt-course-v1",
    b"ambient-temperature-course-v1": b"simumonde-api-ambient-course-v1",
    b"copd-support-comparison-v1": b"simumonde-api-copd-support-v1",
    COPD_WINDOW_MODEL: COPD_WINDOW_RESULT,
    b"copd-roundtrip-audit-v1": b"simumonde-api-copd-roundtrip-v1",
    b"fibrosis-process-restore-audit-v1": b"simumonde-api-fibrosis-process-restore-v1",
    b"sinus-rhythm-transition-v1": b"simumonde-api-sinus-rhythm-transition-v1",
}


TIMELINE_SCHEMA = b"simumonde-fictional-native-timeline-v1"
TIMELINE_RESULT = b"simumonde-api-fictional-native-timeline-v1"
FACTORIAL_SCHEMA = b"simumonde-fictional-native-factorial-v1"
FACTORIAL_RESULT = b"simumonde-factorial-result-v1"
SHUNT_FACTORIAL_SCHEMA = b"simumonde-fictional-native-shunt-factorial-v1"
SHUNT_FACTORIAL_RESULT = b"simumonde-shunt-factorial-result-v1"
NEUTRAL_SHUNT_FACTORIAL = b"pulmonary-shunt-support-factors-v1"
FACTORIAL_MODELS = {
    FACTORIAL_SCHEMA: (b"exercise-level", FACTORIAL_RESULT),
    SHUNT_FACTORIAL_SCHEMA: (b"shunt-model-coefficient", SHUNT_FACTORIAL_RESULT),
}
DECIMAL = re.compile(rb"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")
UNSIGNED = re.compile(rb"[0-9]+")


def timeline_request(raw):
    """Independently admit the v1 fictional request for an offline receipt."""
    require(0 < len(raw) <= REQUEST_LIMIT and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded timeline input")

    def scalar(text, lo, hi):
        require(DECIMAL.fullmatch(text), "nondecimal timeline value")
        value = float(text)
        require(math.isfinite(value) and lo <= value <= hi and math.copysign(1, value) > 0,
                "timeline value outside fictional contract")
        return value

    def offset(text):
        require(UNSIGNED.fullmatch(text) and len(text) <= 64, "invalid timeline offset")
        value = int(text)
        require(value <= 120000 and value % 100 == 0, "offset outside aligned horizon")
        return value

    lines = raw[:-1].split(b"\n")
    require(len(lines) >= 7 and lines[0] == TIMELINE_SCHEMA, "invalid timeline declaration")
    p = lines[1].split(b"\t")
    require(len(p) == 5 and p[0] == b"profile" and p[1] in (b"female", b"male"),
            "invalid fictional profile")
    for value, (low, high) in zip(p[2:], ((18,65),(1,2.5),(30,200)), strict=True):
        scalar(value, low, high)
    initial = lines[2].split(b"\t")
    require(len(initial) == 2 and initial[0] == b"initial-fibrosis", "missing model coefficient")
    coefficient = scalar(initial[1], 0, .35)
    commands, grid = [], []
    support_seen = False
    for line in lines[3:]:
        field = line.split(b"\t")
        if len(field) == 4 and field[0] == b"command" and not grid:
            _, position, control, raw_value = field
            at = offset(position)
            require(0 < at and len(commands) < 8 and (not commands or at > commands[-1][0]),
                    "invalid command order or count")
            if control == b"fixed-virtual-support":
                require(raw_value == b"-" and not support_seen, "only one fixed support preset, without settings")
                support_seen = True
                value = None
            else:
                require(control in (b"exercise-level", b"shunt-model-coefficient"), "unknown fictional control")
                value = scalar(raw_value, 0, .3 if control == b"exercise-level" else .35)
            commands.append((at,control,value))
        elif len(field) == 2 and field[0] == b"sample-ms":
            at = offset(field[1])
            require(len(grid) < 16 and (not grid or at > grid[-1]), "invalid sample ordering")
            grid.append(at)
        else:
            raise ValueError("unexpected fictional timeline field")
    require(3 <= len(grid) <= 16 and grid[0] == 0 and commands
            and any(value is None or value > 0 for _,_,value in commands)
            and all(at in grid[1:-1] for at,_,_ in commands), "timeline is missing a sampled active command")
    return coefficient, commands, grid



def neutral_shunt_factorial(raw):
    """Independently lower the named fictional model without granting its validity."""
    require(isinstance(raw,bytes) and 0 < len(raw) <= REQUEST_LIMIT
            and raw.isascii() and raw.endswith(b"\n"), "invalid neutral factorial envelope")
    lines = raw[:-1].split(b"\n")
    require(len(lines) >= 11 and lines[0] == NEUTRAL_SCHEMA
            and lines[2] == b"model\t"+NEUTRAL_SHUNT_FACTORIAL, "unknown neutral factorial model")
    fields = {b"initial-fibrosis",b"shunt-onset-ms",b"shunt-model-coefficient",
              b"support-ms",b"shunt-withdrawal-ms"}
    params, samples = {}, []
    for line in lines[3:]:
        cols = line.split(b"\t")
        if len(cols)==3 and cols[0]==b"parameter" and not samples:
            _, field, text = cols
            require(field in fields and field not in params
                    and 0 < len(text) <= 64 and DECIMAL.fullmatch(text),
                    "unknown, duplicate or invalid model parameter")
            params[field] = text
        elif len(cols)==2 and cols[0]==b"sample-ms":
            samples.append(line)
        else:
            raise ValueError("unexpected neutral factorial row")
    require(set(params)==fields,"missing neutral factorial parameter")
    def time(field):
        token = params[field]
        require(UNSIGNED.fullmatch(token) and int(token) <= 120000, "invalid neutral factorial offset")
        return int(token)
    commands = [
        (time(b"shunt-onset-ms"),b"shunt-model-coefficient",params[b"shunt-model-coefficient"]),
        (time(b"support-ms"),b"fixed-virtual-support",b"-"),
        (time(b"shunt-withdrawal-ms"),b"shunt-model-coefficient",b"0"),
    ]
    commands.sort(key=lambda row:row[0])
    authored = [SHUNT_FACTORIAL_SCHEMA,lines[1],b"initial-fibrosis\t"+params[b"initial-fibrosis"],
                *(b"\t".join((b"command",str(at).encode(),kind,value)) for at,kind,value in commands),
                *samples,b""]
    return b"\n".join(authored)

def factorial_request(raw):
    """Independently bind the explicitly selected fictional control schema."""
    require(isinstance(raw,bytes), "invalid fictional factorial input")
    if raw.startswith(NEUTRAL_SCHEMA+b"\n"):
        raw = neutral_shunt_factorial(raw)
    schema, _, _ = raw.partition(b"\n")
    model = FACTORIAL_MODELS.get(schema)
    require(model is not None, "invalid fictional factorial declaration")
    primary_kind, _ = model
    initial,commands,grid=timeline_request(TIMELINE_SCHEMA+raw[len(schema):])
    require(2<=len(commands)<=3,"unsupported fictional factorial controls")
    positive=[(at,value) for at,kind,value in commands if kind==primary_kind and value>0]
    fixed=[at for at,kind,_ in commands if kind==b"fixed-virtual-support"]
    zeros=[at for at,kind,value in commands if kind==primary_kind and value==0]
    require(len(positive)==len(fixed)==1 and len(zeros)==len(commands)-2,
            "unsupported fictional factorial controls")
    primary,level=positive[0]
    support=fixed[0]
    earliest,latest=sorted((primary,support))
    withdrawal=zeros[0] if zeros else None
    require(any(earliest<t<latest for t in grid)
            and (withdrawal is None or any(latest<t<withdrawal for t in grid))
            and sum(t>(latest if withdrawal is None else withdrawal) for t in grid)>=2,
            "missing separate, joint or withdrawal observation window")
    return initial,primary,level,support,grid,withdrawal



def cardio_request(raw, *, preset=False):
    """Independently verify one exact neutral fictional multiphysiology document."""
    require(isinstance(raw, bytes) and 0 < len(raw) <= REQUEST_LIMIT
            and raw.isascii() and raw.endswith(b"\n"), "invalid multi-condition request")
    lines = raw[:-1].split(b"\n")
    require(len(lines) >= 15 and lines[0] == NEUTRAL_SCHEMA
            and lines[2] == b"model\t" + (CARDIO_PRESET_MODEL if preset else CARDIO_MODEL),
            "unknown multi-condition document")

    def scalar(text, low, high):
        require(len(text) <= 64 and DECIMAL.fullmatch(text), "nondecimal model value")
        value = float(text)
        require(math.isfinite(value) and low <= value <= high and math.copysign(1, value) > 0,
                "model value outside fictional contract")
        return value

    def time(text):
        require(len(text) <= 6 and UNSIGNED.fullmatch(text), "invalid bounded time")
        n = int(text)
        require(0 <= n <= 120000 and n % 100 == 0 and str(n).encode() == text,
                "time outside aligned horizon")
        return n

    profile = lines[1].split(b"\t")
    require(len(profile) == 5 and profile[0] == b"profile" and profile[1] in (b"male", b"female"),
            "invalid fictional profile")
    for value, (low, high) in zip(profile[2:], ((18, 65), (1, 2.5), (30, 200)), strict=True):
        scalar(value, low, high)
    keys = CARDIO_PARAMETERS + ((b"virtual-preset-ms",) if preset else ())
    parameters, selected, grid = {}, [], []
    known = dict(CARDIO_FIELDS)
    for line in lines[3:]:
        entry = line.split(b"\t")
        kind = entry[0]
        if kind == b"parameter":
            require(len(entry) == 3 and not selected and not grid
                    and entry[1] in keys and entry[1] not in parameters,
                    "invalid model parameter")
            parameters[entry[1]] = entry[2]
        elif kind == b"observe":
            require(len(entry) == 2 and not grid and entry[1] in known and entry[1] not in selected,
                    "unknown, misplaced, or repeated observation")
            selected.append(entry[1])
        elif kind == b"sample-ms":
            require(len(entry) == 2 and len(grid) < 16, "invalid sample count")
            at = time(entry[1])
            require(not grid or at > grid[-1], "unordered sample grid")
            grid.append(at)
        else:
            raise ValueError("unexpected fictional model field")
    require(set(parameters) == set(keys), "incomplete model parameters")
    coefficients = tuple(scalar(parameters[key], 0, cap)
                         for key, cap in zip(CARDIO_PARAMETERS[:3], (.35, .6, .6), strict=True))
    onset, withdrawal = (time(parameters[k]) for k in CARDIO_PARAMETERS[3:5])
    effort = scalar(parameters[CARDIO_PARAMETERS[5]], 0, .3)
    require(coefficients[0] > 0 and sum(coefficients[1:]) > 0 and effort > 0
            and 0 < onset < withdrawal and bool(grid) and grid[0] == 0
            and onset in grid and withdrawal in grid and any(onset < t < withdrawal for t in grid)
            and sum(t > withdrawal for t in grid) >= 2, "missing matched model phase")
    parsed = coefficients, onset, withdrawal, effort, grid, selected
    if not preset:
        return parsed
    activate = time(parameters[b"virtual-preset-ms"])
    require(0 < activate < withdrawal and activate != onset and activate in grid,
            "virtual preset is not at an aligned independent sample")
    return (*parsed, activate)

def copd_window_request(raw):
    """Admit only the authored fictional model; no device settings or state."""
    require(isinstance(raw, bytes) and 0 < len(raw) <= REQUEST_LIMIT
            and raw.isascii() and raw.endswith(b"\n"), "invalid support-window document")
    lines = raw[:-1].split(b"\n")
    require(len(lines) >= 3 and lines[0] == NEUTRAL_SCHEMA
            and lines[2] == b"model\t"+COPD_WINDOW_MODEL, "unknown support-window model")

    def scalar(text, lo, hi):
        require(0 < len(text) <= 64 and DECIMAL.fullmatch(text),
                "invalid support-window numeric parameter")
        v = float(text)
        require(lo <= v <= hi and math.copysign(1, v) > 0,
                "support-window parameter outside fictional range")
        return v

    def offset(text):
        require(0 < len(text) <= 64 and UNSIGNED.fullmatch(text),
                "invalid support-window clock")
        t = int(text)
        require(t <= 60000 and t % 100 == 0, "support-window time outside aligned horizon")
        return t

    profile = lines[1].split(b"\t")
    require(len(profile) == 5 and profile[0] == b"profile" and profile[1] in (b"female", b"male"),
            "invalid fictional support-window profile")
    for value, (lo, hi) in zip(profile[2:], ((18, 65), (1, 2.5), (30, 200)), strict=True):
        scalar(value, lo, hi)

    params, grid = {}, []
    for line in lines[3:]:
        fields = line.split(b"\t")
        if not grid and len(fields) == 3 and fields[0] == b"parameter":
            _, key, value = fields
            require(key in COPD_WINDOW_PARAMETERS and key not in params,
                    "unknown or duplicate support-window parameter")
            params[key] = value
        elif len(fields) == 2 and fields[0] == b"sample-ms":
            t = offset(fields[1])
            require(len(grid) < 16 and (not grid or t > grid[-1]),
                    "invalid support-window grid order or size")
            grid.append(t)
        else:
            raise ValueError("unexpected fictional support-window field")
    require(set(params) == set(COPD_WINDOW_PARAMETERS), "incomplete support-window recipe")
    initial = tuple(scalar(params[k], 0, .35) for k in COPD_WINDOW_PARAMETERS[:3])
    event = tuple(scalar(params[k], 0, .6) for k in COPD_WINDOW_PARAMETERS[3:6])
    require(any(initial) and initial != event and all(a <= b for a,b in zip(initial,event,strict=True)),
            "invalid initial and event model coefficients")
    at, on, off = (offset(params[k]) for k in COPD_WINDOW_PARAMETERS[6:])
    require(len(grid) >= 5 and grid[0] == 0 and 0 < at < on < off < grid[-1]
            and all(t in grid for t in (at,on,off)), "support-window boundaries must be observed")
    return at, on, off, grid


def study_result_schema(raw):
    require(0 < len(raw) <= REQUEST_LIMIT and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded study input")
    if raw.startswith(TIMELINE_SCHEMA+b"\n"):
        timeline_request(raw)
        return TIMELINE_RESULT
    factor_model = FACTORIAL_MODELS.get(raw.partition(b"\n")[0])
    if factor_model is not None:
        factorial_request(raw)
        return factor_model[1]
    if raw.startswith(SCHEMA):
        return b"simumonde-api-airway-support-set-v1"
    header, profile, model, rest = (raw.split(b"\n", 3) + [b""] * 4)[:4]
    require(header == NEUTRAL_SCHEMA and profile.startswith(b"profile\t")
            and model.startswith(b"model\t") and rest,
            "study input is not a supported fictional document")
    if model == b"model\t"+NEUTRAL_SHUNT_FACTORIAL:
        factorial_request(raw)
        return SHUNT_FACTORIAL_RESULT
    schema = STUDY_MODELS.get(model.removeprefix(b"model\t"))
    require(schema is not None, "fictional model is not enabled for offline study")
    if schema in (CARDIO_RESULT, CARDIO_PRESET_RESULT):
        cardio_request(raw, preset=schema == CARDIO_PRESET_RESULT)
    if schema == COPD_WINDOW_RESULT:
        copd_window_request(raw)
    return schema


def request_body(raw):
    study_result_schema(raw)
    return raw


def batch_request(raw):
    """Validate all authored cases before a single native worker may run."""
    require(isinstance(raw,bytes) and 0 < len(raw) <= BATCH_REQUEST_LIMIT
            and raw.isascii() and raw.endswith(b"\n"), "invalid study batch size or encoding")
    first,*cases = raw[:-1].split(b"\n")
    require(first == BATCH_SCHEMA and 2 <= len(cases) <= 4, "invalid study batch schema or count")
    result, known = [], set()
    for line in cases:
        row = line.split(b"\t")
        require(len(row)==3 and row[0]==b"case" and BATCH_ID.fullmatch(row[1])
                and row[1] not in known, "invalid or duplicate batch case")
        item = base64.b64decode(row[2], validate=True)
        require(base64.b64encode(item) == row[2], "noncanonical request encoding")
        require(study_result_schema(item) in (CARDIO_RESULT, CARDIO_PRESET_RESULT, SHUNT_FACTORIAL_RESULT),
                "case is outside the bounded offline batch contract")
        known.add(row[1])
        result.append((row[1].decode("ascii"),item))
    return result


def compose_batch(cases):
    require(2 <= len(cases) <= 4, "provide two to four named request files")
    parts = [BATCH_SCHEMA]
    for name,item in cases:
        require(isinstance(name,str) and name.isascii(),"invalid case name")
        require(isinstance(item,bytes) and len(item)<=REQUEST_LIMIT,"invalid case request")
        parts.append(b"\t".join((b"case",name.encode("ascii"),base64.b64encode(item))))
    packed = b"\n".join(parts)+b"\n"
    batch_request(packed)
    return packed


def safe_relative(raw):
    require(isinstance(raw, str) and len(raw) <= 200, "invalid manifest path")
    path = PurePosixPath(raw)
    require(path.as_posix() == raw and not path.is_absolute() and path.suffix == ".json"
            and 1 <= len(path.parts) <= 4
            and all(part not in {".", ".."} and PATH_COMPONENT.fullmatch(part)
                    for part in path.parts), "invalid manifest path")
    return path


def native_identity(rust, pulse):
    return {"rust_api_sha256": digest(read_regular(rust, MAX_BINARY)),
            "pulse_probe_sha256": digest(read_regular(pulse, MAX_BINARY))}


def snapshot_native(rust, pulse, dest, expected):
    """Use only the exact copied bytes measured against externally trusted digests."""
    bodies = {"rust_api_sha256": read_regular(rust, MAX_BINARY),
              "pulse_probe_sha256": read_regular(pulse, MAX_BINARY)}
    require({key: digest(value) for key,value in bodies.items()} == expected,
            "configured executables do not match trusted identities")
    dest.mkdir(mode=0o700)
    suffix = ".exe" if os.name == "nt" else ""
    tools = [dest / ("simumonde-api"+suffix), dest / ("pulse-probe"+suffix)]
    for target, body in zip(tools, bodies.values()):
        with target.open("xb") as file:
            file.write(body)
        target.chmod(0o500)
    return tuple(tools)


def snapshot_data(root, dest=None):
    """Copy the measured payload, or recheck the same manifest without copying."""
    require(stat.S_ISDIR(root.lstat().st_mode), "technical data root is not a directory")
    raw = read_regular(root / MANIFEST, MAX_ASSET)
    m = json.loads(raw, object_pairs_hook=unique_object)
    require(isinstance(m, dict) and set(m) == {"source_revision", "source_workbook_sha256", "files"}
            and m["source_revision"] == REVISION and m["source_workbook_sha256"] == WORKBOOK_SHA
            and isinstance(m["files"], list) and 1 <= len(m["files"]) <= 512,
            "unsupported training data manifest")
    if dest is not None:
        dest.mkdir(mode=0o700)
    seen = set()
    total = 0
    for entry in m["files"]:
        require(isinstance(entry, list) and len(entry) == 2, "invalid manifest entry")
        name, expected = entry
        path = safe_relative(name)
        require(name != MANIFEST and name.casefold() not in seen and isinstance(expected, str)
                and SHA_RE.fullmatch(expected), "duplicate manifest path or invalid digest")
        seen.add(name.casefold())
        parent = root
        for part in path.parts[:-1]:
            parent = parent / part
            require(stat.S_ISDIR(parent.lstat().st_mode), "invalid manifest directory")
        body = read_regular(root / path, MAX_ASSET)
        total += len(body)
        require(total <= MAX_BUNDLE and digest(body) == expected, "technical asset hash or size mismatch")
        if dest is not None:
            out = dest / path
            out.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            with out.open("xb") as file:
                file.write(body)
    if dest is not None:
        (dest / MANIFEST).write_bytes(raw)
    return digest(raw), len(seen)


WINDOW_FAILURE_FRAMES = {
    b"simumonde-request-error-v1\tnative-window-deadline\n":
        ("native-window-deadline", "native support-window deadline exceeded"),
    b"simumonde-request-error-v1\tnative-window-invalid-output\n":
        ("native-window-invalid-output", "invalid observation from native support-window worker"),
    b"simumonde-request-error-v1\tnative-window-unavailable\n":
        ("native-window-unavailable", "configured native support-window worker unavailable"),
    b"simumonde-request-error-v1\tnative-window-unmatched-baseline\n":
        ("native-window-unmatched-baseline", "native support-window traces do not share the required baseline"),
    b"simumonde-request-error-v1\tnative-window-parallel-roots\n":
        ("native-window-parallel-roots", "private native support-window technical copies are not independent and matching"),
}


class NativeWindowRefusal(ValueError):
    """A fixed code, never native stdout or stderr."""
    def __init__(self, code, message):
        super().__init__(message)
        self.code = code


def collect_worker(args, *, cwd, input, env, timeout, output_limit,
                   private_checkpoint=False, window_error_frame=False):
    """Bound a trusted worker's streams and process group, returning no partial output."""
    require(type(private_checkpoint) is bool and type(window_error_frame) is bool
            and not (private_checkpoint and window_error_frame), "invalid private worker contract")
    limit=8*1024*1024+32768 if private_checkpoint else REQUEST_LIMIT
    out_limit=limit if private_checkpoint else 32768
    require(isinstance(input,bytes) and 0 < len(input) <= limit
            and math.isfinite(timeout) and 0 < timeout <= 700
            and type(output_limit) is int and 0 < output_limit <= out_limit,
            "invalid worker resource bound")
    grouped = os.name == "posix"
    proc = subprocess.Popen(args,cwd=cwd,env=env,stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                            start_new_session=grouped)
    outcome = Queue()
    threads = []

    def send():
        try:
            with proc.stdin:
                proc.stdin.write(input)
            outcome.put(("stdin",True))
        except OSError:
            outcome.put(("stdin",None))

    def receive(label,reader,limit):
        try:
            with reader:
                raw = reader.read(limit+1)
            outcome.put((label,raw if len(raw)<=limit else None))
        except OSError:
            outcome.put((label,None))

    specs = [(send,()), (receive,("stdout",proc.stdout,output_limit)),
             (receive,("stderr",proc.stderr,4096))]
    deadline = time.monotonic()+timeout
    try:
        for target,args_ in specs:
            thread = threading.Thread(target=target,args=args_,daemon=True)
            thread.start()
            threads.append(thread)
        result = {}
        for _ in specs:
            remaining = deadline-time.monotonic()
            require(remaining>0,"native worker deadline exceeded")
            try:
                label,value = outcome.get(timeout=remaining)
            except Empty as error:
                raise ValueError("native worker deadline exceeded") from error
            require(value is not None, f"native worker {label} failed or exceeded its bound")
            result[label] = value
        try:
            code = proc.wait(timeout=max(0.,deadline-time.monotonic()))
        except subprocess.TimeoutExpired as error:
            raise ValueError("native worker deadline exceeded") from error
        # Recognize a single complete error frame only for the exact adapter
        # operation that promises it. A native program's free-form stderr,
        # malformed frame, or partially published trajectory stays private.
        if window_error_frame and code==2 and not result["stdout"]:
            refused=WINDOW_FAILURE_FRAMES.get(result["stderr"])
            if refused is not None:
                raise NativeWindowRefusal(*refused)
        require(code==0 and not result["stderr"],"native study did not complete")
        return result["stdout"]
    except BaseException:
        try:
            if grouped:
                # The worker is launched as the leader of a fresh session.
                os.killpg(proc.pid,signal.SIGKILL)
            elif proc.poll() is None:
                proc.kill()
        except PermissionError:
            # Some POSIX runners deny group signalling even when the child is
            # ours. Try the individual child without replacing the worker error.
            if grouped:
                try:
                    if proc.poll() is None:
                        proc.kill()
                except (PermissionError, ProcessLookupError):
                    pass
        except ProcessLookupError:
            pass
        try:
            proc.wait(timeout=2)
        except (subprocess.TimeoutExpired, OSError):
            # Cleanup is bounded and best effort. A changed process state
            # must not replace the error that rejected this worker's result.
            pass
        raise
    finally:
        for thread in threads:
            thread.join(timeout=.2)


def bound_preset_timing(first, second):
    """Admit only identical fictional model inputs with a different preset boundary."""
    a,b = (cardio_request(req,preset=True) for req in (first,second))
    require(first.split(b"\n",2)[1] == second.split(b"\n",2)[1]
            and a[:6] == b[:6], "pair must use one profile, schedule, sample grid and signal selection")
    require(a[6] < b[6], "preset timing pair must be different and ordered")
    return a[6],b[6]
