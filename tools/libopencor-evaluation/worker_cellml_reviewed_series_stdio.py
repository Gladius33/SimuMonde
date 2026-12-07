#!/usr/bin/env python3
"""Evaluate only operator-pinned local mathematical CellML studies."""
import io
import json
import math
from pathlib import Path
import platform
import re
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

# -I is used by the installed Rust host. Only this reviewed helper's module
# directory is subsequently added, never the active directory or PYTHONPATH.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import audit_local_cellml_bundle as audit
import preflight_local_cellml_bundle as vendor
import seal_local_cellml_bundle as seal
import reviewed_cellml_initial as initial
import reviewed_cellml_volume as volume

REQUEST = "simumonde-cellml-reviewed-series-request-v1"
RESULT = "simumonde-cellml-reviewed-series-result-v1"
PROFILE = "simumonde-cellml-reviewed-series-profile-v1"
SEGMENT_REQUEST = "simumonde-cellml-reviewed-offset-segment-request-v1"
SEGMENT_RESULT = "simumonde-cellml-reviewed-offset-segment-result-v1"
SEGMENT_PROFILE = "simumonde-cellml-reviewed-offset-segment-profile-v1"
MAX_ABSOLUTE_MS = 60_000
ENGINE = "libopencor-reviewed-series-1.20261113.0"
SCOPE = "operator-reviewed-mathematical-model-no-clinical-use"
MAX_REQUEST = 1024
MAX_REPLY = 32768
MAX_PROFILE = 8192
MAX_STEP = 200
MAX_SAMPLES = 65
MAX_HORIZON = 4000
LABEL = re.compile(r"[a-z][a-z0-9_-]{0,35}")
STATE = re.compile(r"[A-Za-z][A-Za-z0-9_]{0,47}(?:/[A-Za-z][A-Za-z0-9_]{0,47}){1,5}")
UNITS = {"dimensionless", "pa", "l"}
require = audit.require


def positive_integer(value, ceiling):
    require(re.fullmatch(r"[1-9][0-9]{0,4}", value) is not None, "invalid integer")
    result = int(value)
    require(result <= ceiling, "invalid integer bound")
    return result


def pattern(rx, value):
    return type(value) is str and rx.fullmatch(value) is not None


def request(raw):
    require(0 < len(raw) <= MAX_REQUEST and raw.endswith(b"\n"), "invalid input size")
    header, identity, *remainder = raw[:-1].decode("ascii").split("\n")
    strict_volume=header in {volume.REQUEST,volume.CLOCK_REQUEST}
    clocked=header in {volume.CLOCK_REQUEST,volume.CLOCK_SEGMENT_REQUEST}
    if clocked:
        row,*remainder=remainder
        label,clock=row.split("\t")
        require(label=="model-clock" and clock in {"second","minute"}, "explicit reviewed model clock expected")
    else:
        clock=None
    starts_at_offset=header in {SEGMENT_REQUEST,volume.CLOCK_SEGMENT_REQUEST}
    if starts_at_offset:
        first,*remainder=remainder
        label,start=first.split("\t")
        require(label=="segment-start-ms", "segment clock is required")
        start_ms=positive_integer(start,MAX_ABSOLUTE_MS-1)
    else:
        start_ms=0
    grid,*observations=remainder
    identity, grid = identity.split("\t"), grid.split("\t")
    require(header in {REQUEST,initial.SCHEMA,SEGMENT_REQUEST,volume.REQUEST,volume.CLOCK_REQUEST,volume.CLOCK_SEGMENT_REQUEST} and len(identity) == 2
            and identity[0] == "reviewed-profile-sha256" and pattern(audit.SHA256, identity[1])
            and len(grid) == 3 and grid[0] == "grid-ms", "invalid study input")
    step, steps = positive_integer(grid[1], MAX_STEP), positive_integer(grid[2], MAX_SAMPLES - 1)
    require(step * steps <= MAX_HORIZON and start_ms + step*steps <= MAX_ABSOLUTE_MS
            and 1 <= len(observations) <= 8, "study exceeds scope")
    selected,settings = {},{}
    for line in observations:
        if line.startswith("initial-micro\t"):
            require(header in {initial.SCHEMA,SEGMENT_REQUEST,volume.CLOCK_SEGMENT_REQUEST} and not selected,"initial settings must precede observations")
            key,unit,micros=initial.setting(line.split("\t",1)[1],settings)
            settings[key]=(unit,micros)
        else:
            kind, key, unit = line.split("\t")
            require(kind == "observe" and pattern(LABEL, key) and key not in selected and unit in UNITS
                    and len(selected)<4, "invalid observed state or declared unit")
            selected[key] = unit
    require(bool(selected) and ((header in {initial.SCHEMA,SEGMENT_REQUEST,volume.CLOCK_SEGMENT_REQUEST})==bool(settings)),"missing initial settings or channels")
    if strict_volume:
        require(len(selected)==1 and list(selected.values())==["l"],
                "strict volume requires one litre observation")
    if header==volume.CLOCK_SEGMENT_REQUEST:
        require(len(settings)==1 and len(selected)==1 and list(selected.values())==["l"]
                and next(iter(settings.values()))[0]=="l", "clocked segment requires a litre input and output")
    return identity[1], step, steps, selected, settings, start_ms, strict_volume, clock


def finite(value):
    return type(value) in (float, int) and -1e9 <= value <= 1e9 and math.isfinite(value)


def reviewed_profile(raw, expected_sha, req):
    require(len(raw) <= MAX_PROFILE and pattern(audit.SHA256, expected_sha)
            and audit.digest(raw) == expected_sha == req[0], "operator profile pin did not verify")
    profile = json.loads(raw.decode("ascii"), object_pairs_hook=audit.unique_object,
                         parse_constant=audit.nonstandard_constant)
    keys = {"schema","scope","snapshot_sha256","capture_pins_sha256","max_horizon_ms","channels"}
    if req[4]:
        keys.add("initial")
    if req[5]:
        keys.add("clock")
    if req[7]:
        keys.add("model_clock")
    expected_schema=(volume.CLOCK_PROFILE if req[7] else volume.PROFILE) if req[6] else (
        (volume.CLOCK_SEGMENT_PROFILE if req[7] else SEGMENT_PROFILE) if req[5] else
        (initial.PROFILE if req[4] else PROFILE)
    )
    expected_scope=volume.SCOPE if req[6] else SCOPE
    require(type(profile) is dict and set(profile) == keys and profile["schema"] == expected_schema
            and profile["scope"] == expected_scope and pattern(audit.SHA256, profile["snapshot_sha256"])
            and pattern(audit.SHA256, profile["capture_pins_sha256"]), "unexpected reviewed profile scope")
    if req[7]:
        require(profile["model_clock"]==req[7], "operator model clock differs from request")
    bound = profile["max_horizon_ms"]
    require(type(bound) is int and req[1]*req[2] <= bound <= MAX_HORIZON, "outside approved time horizon")
    if req[5]:
        clock=profile["clock"]
        require(type(clock) is dict and set(clock)=={"min_start_ms","max_end_ms"},
                "segment profile must define the exact allowed clock window")
        lower,upper=clock["min_start_ms"],clock["max_end_ms"]
        require(type(lower) is int and type(upper) is int
                and 0 < lower <= req[5] < req[5]+req[1]*req[2] <= upper <= MAX_ABSOLUTE_MS,
                "segment lies outside the reviewed clock window")
    states = profile["channels"]
    require(type(states) is dict and 1 <= len(states) <= 8, "too many supported channels")
    names = set()
    for alias, item in states.items():
        fields = {"state","unit","scale","lower","upper","max_solver_difference"}
        require(pattern(LABEL, alias) and type(item) is dict and set(item) == fields
                and pattern(STATE, item["state"]) and item["state"] not in names
                and type(item["unit"]) is str and item["unit"] in UNITS, "reviewed channel malformed")
        numbers = item["scale"],item["lower"],item["upper"],item["max_solver_difference"]
        require(all(finite(n) for n in numbers) and 1e-12 <= numbers[0] <= 1e6
                and numbers[1] < numbers[2] and 0 < numbers[3] <= (numbers[2]-numbers[1]),
                "invalid reviewed channel bounds")
        names.add(item["state"])
    require(all(alias in states and states[alias]["unit"] == unit for alias,unit in req[3].items()),
            "the reviewed model does not expose those states and units")
    if req[4]:
        initial.validate_profile(profile,req[4])
    return profile


def native_settings(engine, model, settings):
    planned=[]
    for _,_,_,component,variable,decimal in settings:
        change=engine.SedChangeAttribute(component,variable,decimal)
        target=f"/cellml:model/cellml:component[@name='{component}']/cellml:variable[@name='{variable}']"
        require(change.target==target and change.new_value==decimal
                and not change.has_errors and not change.has_warnings and model.add_change(change),
                "native changes did not retain the reviewed targets and values")
        planned.append((target,decimal))
    require(model.change_count==len(planned) and not model.has_errors and not model.has_warnings
            and all(model.change(i).target==target and model.change(i).new_value==decimal
                    for i,(target,decimal) in enumerate(planned)), "native model retained a different change plan")


def confirm_initial_values(result, settings):
    if not settings:
        return
    require(result.constant_count <= 128 and result.state_count <= 64,
            "native initial variables outside reviewed size bound")
    for _,_,_,component,variable,decimal in settings:
        name=f"{component}/{variable}"
        # A proposed setting is not a receipt. Read it back at the native
        # time origin from exactly one initial state or constant in both runs.
        choices=[result.state(i) for i in range(result.state_count) if result.state_name(i)==name]
        choices.extend(result.constant(i) for i in range(result.constant_count) if result.constant_name(i)==name)
        require(len(choices)==1 and len(choices[0])>0 and math.isfinite(choices[0][0])
                and float(choices[0][0])==float(decimal), "native initial value does not exactly match the setting")


def native_series(engine, source, start_ms, step, steps, approved, settings, algorithm, seconds_per_unit):
    model_file = engine.File(str(source))
    require(not model_file.has_errors and not model_file.has_warnings, "model parser rejected strict review")
    doc = engine.SedDocument()
    model = engine.SedModel(doc, model_file)
    native_settings(engine,model,settings)
    timing = engine.SedUniformTimeCourse(doc)
    def model_time(ms):
        return ms / (1000. * seconds_per_unit)
    timing.initial_time = model_time(start_ms)
    timing.output_start_time = model_time(start_ms)
    timing.output_end_time = model_time(start_ms + step * steps)
    timing.number_of_steps = steps
    if algorithm == "cvode":
        solver = engine.SolverCvode()
        solver.relative_tolerance = 1e-10
        solver.absolute_tolerance = 1e-12
    else:
        solver = engine.SolverFourthOrderRungeKutta()
        solver.step = .00005 / seconds_per_unit
    timing.ode_solver = solver
    task = engine.SedTask(doc, model, timing)
    require(doc.add_model(model) and doc.add_simulation(timing) and doc.add_task(task), "native setup failed")
    require(not doc.has_errors and not doc.has_warnings, "native setup diagnostics are not clean")
    run = doc.instantiate()
    require(not run.has_errors and not run.has_warnings and run.task_count == 1, "native setup failed")
    run.run()
    require(not run.has_errors and not run.has_warnings, "native calculation failed")
    out = run.task(0)
    require(not out.has_errors and not out.has_warnings and 1 <= out.state_count <= 64,
            "native output lacks a reviewed observable topology")
    indexes = {out.state_name(i):i for i in range(out.state_count)}
    require(len(indexes)==out.state_count and all(item["state"] in indexes for item in approved),
            "native output changed shape")
    times = out.voi
    require(len(times)==steps+1 and all(math.isfinite(t) and abs(t-model_time(start_ms+i*step)) < 1e-12
                                       for i,t in enumerate(times)), "native solver did not return the exact grid")
    confirm_initial_values(out,settings)
    columns=[]
    for item in approved:
        observed=out.state(indexes[item["state"]])
        require(len(observed)==steps+1, "incomplete native column")
        mapped=[float(v)*item["scale"] for v in observed]
        require(all(math.isfinite(v) and item["lower"] <= v <= item["upper"] for v in mapped),
                "native sample outside reviewed range")
        columns.append(mapped)
    return columns


def run(raw, snapshot, pins, profile_path, expected_profile, wheel):
    req=request(raw)
    profile_raw, _=audit.read_bounded(profile_path, MAX_PROFILE)
    profile=reviewed_profile(profile_raw, expected_profile, req)
    bytes_, _=audit.read_bounded(snapshot, seal.MAX_SNAPSHOT)
    pin_bytes, _=audit.read_bounded(pins, audit.MAX_PIN)
    require(audit.digest(pin_bytes)==profile["capture_pins_sha256"],"wrong private capture pins")
    observed,files=seal.decode(bytes_,profile["snapshot_sha256"],pin_bytes)
    # The legacy profile has no explicit alternative clock. A later
    # opt-in clock profile must verify its own physical time declaration.
    if profile.get("model_clock") != "minute":
        audit.verify_implicit_seconds(files)
    settings=initial.prepare(profile,req[4],observed,files)
    require(platform.system()=="Linux" and platform.machine()=="x86_64" and sys.version_info[:2]==(3,12),
            "this provider is qualified only on reviewed Linux x86_64")
    vendor_bytes,_=audit.read_bounded(wheel,vendor.MAX_WHEEL)
    require(audit.digest(vendor_bytes)==vendor.WHEEL_SHA256,"wrong local provider artifact")
    selectors=list(req[3].items())
    reviewed=[profile["channels"][alias] for alias,_ in selectors]
    seconds_per_unit=1
    if req[6]:
        seconds_per_unit=volume.verify_observables(observed,files,reviewed,model_clock=req[7] or "second")
    elif any(unit=="l" for unit,_ in req[4].values()):
        physical_outputs=[v for v in reviewed if v["unit"]=="l"]
        if physical_outputs:
            seconds_per_unit=volume.verify_observables(observed,files,physical_outputs,model_clock=req[7] or "second")
        else:
            volume.verify_clock_seconds(observed,files)
    with tempfile.TemporaryDirectory(prefix="simumonde-cellml-reviewed-series-") as directory:
        root=Path(directory)
        model_dir,wheel_dir=root/"models",root/"wheel"
        model_dir.mkdir()
        with zipfile.ZipFile(io.BytesIO(vendor_bytes)) as z:
            z.extractall(wheel_dir)
        for name,data in files.items():
            (model_dir/name).write_bytes(data)
        sys.path.insert(0,str(wheel_dir))
        import libopencor as co
        require(co.__version__==vendor.RELEASE and co.libcellml_version_string()=="0.7.2"
                and co.sundials_version_string()=="7.7.0", "runtime identity differs")
        cv,rk=[native_series(co,model_dir/observed["entry"],req[5],req[1],req[2],reviewed,settings,algorithm,seconds_per_unit)
               for algorithm in ("cvode","rk4")]
    schema=(volume.CLOCK_RESULT if req[7] else volume.RESULT) if req[6] else (
        (volume.CLOCK_SEGMENT_RESULT if req[7] else SEGMENT_RESULT) if req[5] else
        (initial.RESULT if settings else RESULT)
    )
    scope=volume.SCOPE if req[6] else SCOPE
    lines=[f"{schema}\t{ENGINE}\t{req[0]}\t{profile['snapshot_sha256']}\t{scope}"]
    if req[7]:
        lines.append(f"model-clock\t{req[7]}\tseconds-per-unit\t{seconds_per_unit}")
    if req[5]:
        lines.append(f"segment-start-ms\t{req[5]}")
    lines.extend(f"applied-initial-micro\t{name}\t{unit}\t{micros}" for name,unit,micros,_,_,_ in settings)
    lines.extend(f"observe\t{name}\t{unit}" for name,unit in selectors)
    for i in range(req[2]+1):
        output=[]
        for j,item in enumerate(reviewed):
            a,b=cv[j][i],rk[j][i]
            require(abs(a-b)<=item["max_solver_difference"],"native solvers exceed reviewed discrepancy")
            output.extend([repr(a),repr(b)])
        lines.append(f"row\t{req[5]+i*req[1]}\t"+"\t".join(output))
    lines.append(f"complete\t{req[2]+1}\tno-patient-treatment-or-outcomes")
    result=("\n".join(lines)+"\n").encode("ascii")
    require(len(result)<=MAX_REPLY,"native result outside publication bound")
    return result


def main():
    try:
        require(len(sys.argv)==6,"unexpected operator arguments")
        snap,pins,profile,pin,wheel=sys.argv[1:]
        result=run(sys.stdin.buffer.read(MAX_REQUEST+1),Path(snap),Path(pins),Path(profile),pin,Path(wheel))
    except (OSError,ValueError,TypeError,KeyError,AttributeError,RecursionError,ImportError,
            RuntimeError,ET.ParseError,zipfile.BadZipFile):
        print("reviewed CellML worker refused the study or runtime",file=sys.stderr)
        return 2
    sys.stdout.buffer.write(result)
    return 0


if __name__=="__main__":
    raise SystemExit(main())
