"""A native libOpenCOR comparison for a fixed, anonymous CellML exchange."""

import math
from pathlib import Path
import re
import sys
import tempfile


SCHEMA = "simumonde-cellml-passive-request-v1"
RESULT = "simumonde-cellml-passive-native-v1"
SCOPE = "dimensionless-conservative-mathematics-only"
ENGINE = "1.20261113.0"
MAX_REQUEST = 256
TOKEN = re.compile(r"0|[1-9][0-9]{0,4}", re.ASCII)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def parse(raw):
    require(0 < len(raw) <= MAX_REQUEST and raw.isascii() and raw.endswith(b"\n"),
            "invalid request envelope")
    rows = raw.decode("ascii").split("\n")[:-1]
    require(len(rows) == 5 and rows[0] == SCHEMA, "invalid passive CellML schema")
    require(rows[1] in ("exchange\tone-way", "exchange\treversible"), "unknown exchange model")
    mode = rows[1].split("\t")[1]

    def pair(line, name):
        fields = line.split("\t")
        require(len(fields) == 3 and fields[0] == name and all(TOKEN.fullmatch(v) for v in fields[1:]),
                "invalid typed request field")
        return tuple(map(int, fields[1:]))

    left, right = pair(rows[2], "initial-permille")
    forward, reverse = pair(rows[3], "rate-permille-per-second")
    step, intervals = pair(rows[4], "grid")
    require(1 <= left + right <= 4000 and 1 <= forward <= 2000 and 0 <= reverse <= 2000
            and (reverse == 0) == (mode == "one-way"), "initial state or rate outside scope")
    require(100 <= step <= 1000 and step % 100 == 0 and 2 <= intervals <= 16 and step * intervals <= 10000,
            "grid outside scope")
    return mode, left, right, forward, reverse, step, intervals


def cellml(left, right, forward, reverse):
    # All substitutions are already validated integers. No user XML, URI,
    # importer, reaction term, expression, unit alias or provider selection.
    return f'''<?xml version="1.0" encoding="UTF-8"?>
<model name="neutral_exchange" xmlns="http://www.cellml.org/cellml/2.0#">
 <units name="per_second"><unit units="second" exponent="-1"/></units>
 <component name="exchange">
  <variable name="t" units="second"/>
  <variable name="source" units="dimensionless" initial_value="{left / 1000:.3f}"/>
  <variable name="sink" units="dimensionless" initial_value="{right / 1000:.3f}"/>
  <variable name="forward" units="per_second" initial_value="{forward / 1000:.3f}"/>
  <variable name="reverse" units="per_second" initial_value="{reverse / 1000:.3f}"/>
  <math xmlns="http://www.w3.org/1998/Math/MathML">
   <apply><eq/><apply><diff/><bvar><ci>t</ci></bvar><ci>source</ci></apply><apply><minus/>
    <apply><times/><ci>reverse</ci><ci>sink</ci></apply><apply><times/><ci>forward</ci><ci>source</ci></apply>
   </apply></apply>
   <apply><eq/><apply><diff/><bvar><ci>t</ci></bvar><ci>sink</ci></apply><apply><minus/>
    <apply><times/><ci>forward</ci><ci>source</ci></apply><apply><times/><ci>reverse</ci><ci>sink</ci></apply>
   </apply></apply>
  </math>
 </component>
</model>
'''.encode("ascii")


def native_curve(engine, model, step, count, algorithm):
    source = engine.File(str(model))
    document = engine.SedDocument()
    encoded = engine.SedModel(document, source)
    timing = engine.SedUniformTimeCourse(document)
    timing.initial_time = 0.
    timing.output_start_time = 0.
    timing.output_end_time = step * count / 1000.
    timing.number_of_steps = count
    if algorithm == "cvode":
        solver = engine.SolverCvode()
        solver.relative_tolerance = 1e-10
        solver.absolute_tolerance = 1e-12
    else:
        solver = engine.SolverFourthOrderRungeKutta()
        solver.step = .005
    timing.ode_solver = solver
    task = engine.SedTask(document, encoded, timing)
    require(not source.has_errors and document.add_model(encoded) and document.add_simulation(timing)
            and document.add_task(task), "native setup failed")
    instance = document.instantiate()
    require(not instance.has_errors and instance.task_count == 1, "native instance refused")
    instance.run()
    require(not instance.has_errors, "native solver refused")
    result = instance.task(0)
    require(not result.has_errors and result.state_count == 2, "unexpected native state")
    names = {result.state_name(i): i for i in range(result.state_count)}
    require(set(names) == {"exchange/source", "exchange/sink"}, "unexpected native channels")
    a, b = [result.state(names[name]) for name in ("exchange/source", "exchange/sink")]
    require(len(result.voi) == len(a) == len(b) == count + 1, "incorrect native sample count")
    rows = []
    for i, (t, x, y) in enumerate(zip(result.voi, a, b, strict=True)):
        require(abs(t - i * step / 1000.) < 1e-12 and math.isfinite(x) and math.isfinite(y),
                "incorrect native grid or values")
        rows.append((float(x), float(y)))
    return rows


def run(request):
    mode, left, right, forward, reverse, step, count = request
    import libopencor as engine
    require(engine.__version__ == ENGINE and engine.libcellml_version_string() == "0.7.2"
            and engine.sundials_version_string() == "7.7.0", "runtime identity does not match the reviewed pin")
    with tempfile.TemporaryDirectory(prefix="simumonde-cellml-private-") as directory:
        model = Path(directory) / "exchange.cellml"
        model.write_bytes(cellml(left, right, forward, reverse))
        a, b = [native_curve(engine, model, step, count, mode) for mode in ("cvode", "rk4")]
    lines = [f"{RESULT}\t{ENGINE}\t{SCOPE}\t{mode}",
             "columns\ttime-ms\tcvode-source\tcvode-sink\trk4-source\trk4-sink"]
    for i, (first, second) in enumerate(zip(a, b, strict=True)):
        lines.append("\t".join(("row", str(i * step), *(repr(value) for value in (*first, *second)))))
    lines.append(f"complete\t{count + 1}\tno-patient-treatment-or-outcomes")
    return ("\n".join(lines) + "\n").encode("ascii")


def main():
    try:
        require(len(sys.argv) == 1, "unexpected native worker argument")
        request = parse(sys.stdin.buffer.read(MAX_REQUEST + 1))
        output = run(request)
    except (OSError, ValueError, ImportError, RuntimeError, TypeError, AttributeError):
        print("CellML passive worker refused the request or runtime", file=sys.stderr)
        return 2
    sys.stdout.buffer.write(output)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
