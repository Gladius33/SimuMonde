# Optional Physiolibrary component comparison

This independent Linux laboratory probe is not part of the medical API.
It does not share state, silently switch an engine, simulate a patient,
or validate clinical models or treatments. It uses no bundled vendor source
or binary. Only run a pre-trusted, operator-supplied executable and FMU;
the checksum must come from the trusted build, not from an untrusted upload.

- Candidate: [Physiolibrary v3.0.0](https://github.com/MarekMatejak/Physiolibrary/tree/0ef8b5848b8bd08912a1713d0641b6bb03c3e3b2)
  with its pinned Chemical submodule and Modelica Standard Library v4.0.0.
  Review the [upstream license scope](https://build.openmodelica.org/Documentation/Physiolibrary.UsersGuide.License.html)
  separately if you plan to distribute anything.
- Component: `Physiolibrary.Fluid.Examples.Windkessel_4element`.
  [OpenModelica](https://openmodelica.org/doc/OpenModelicaUsersGuide/latest/fmitlm.html)
  can export it as FMI 2.0 Co-Simulation. Build it outside SimuMonde.
- For a direct CSV reference, request a 5-second run with 250 intervals and
  include `time`, `pressureMeasure.pressure`, `resistance.volumeFlowRate`,
  `resistance.q_in.p`, and `resistance.q_out.p`. The unmodified four-element
  example's resistor equation supplies a mechanical consistency check.
- For an independently produced FMI trace, run the trusted FMU using
  OMSimulator in Co-Simulation mode with a 0.02-second communication step
  for 5 seconds and CSV output. The comparison checks 251 shared points
  within engineering regression tolerances of 1 Pa and 1e-8 m³/s.
  These tolerances do not describe accuracy for any clinical use.

```sh
python3 tools/physiolibrary-evaluation/run-component.py check \
  "$TRUSTED_FMU" --expect-sha256 "$TRUSTED_SHA256"
python3 tools/physiolibrary-evaluation/run-component.py run \
  "$TRUSTED_FMU" --expect-sha256 "$TRUSTED_SHA256" --omsimulator "$ABS_OMSIMULATOR"
python3 tools/physiolibrary-evaluation/compare-component.py "$DIRECT_CSV" "$FMI_CSV"
```

A successful process exit by itself is not evidence that a simulation
produced a complete trajectory. The trace checker rejects fewer than 251
distinct times, wrong units in FMU metadata, absent signals, non-finite
values and mechanical equation mismatches. The comparison separately
rejects missing grid points and excess actual differences. The reduced
vascular example is a candidate reference, not a fully calibrated or
validated model of a person.

### Diagnose the native exports without relaxing the acceptance bounds

`diagnose-native.py` projects only the unmodified reference above.
OpenModelica's direct CSV may omit the fixed outlet. Supply the actual
compiler initialization XML and a native log produced by the separately
trusted direct executable with `-output=veins.pressure_start`. The
diagnostic checks the compiler alias and the recorded calculated value;
it does not infer a constant outlet from the same flow equation that
it is supposed to verify. It accepts coherent bare or component-prefixed
FMI names, not an ambiguous mixture. The last observed row is used at
a duplicate time; mechanical consistency is checked on all rows.

For a compiler-pinned private experiment, pass `--fmu`,
`--expect-fmu-sha256`, `--direct-csv`, `--direct-init`,
`--direct-log` and `--communication-csv STEP CSV` (0.02 and/or 0.005).
The tool reports the maximum differences and original 1 Pa and
1e-8 m³/s bounds on the same 251-point grid. Exit status 1 reports a
valid comparison that failed those bounds, not a component
qualification. A status of 2 means the input could not be verified.
This diagnostic does not run either compiled artifact or establish the
origins of supplied observations. No vendor model or compiled artifact
is distributed.

### Keep the observations fixed when refining co-simulation communication

The optional `sample-cs-grid.py` uses locally approved FMPy 0.3.27
and the exact trusted FMI 2.0 CS artifact. Specify the artifact digest,
an explicit numerical refinement factor, a new `--csv` file and
optionally a new `--audit` file. It uses exactly 250×factor native
communication calls while reading four named outputs at the same
251 times. The sampler neither produces a dense curve between
observations nor infers all of the calls from their sparse output.

Supply at least two `--case CSV AUDIT` pairs to
`diagnose-refined-cs.py`, together with the trusted FMI digest and
direct artifacts specified above. The original accuracy bounds are
unchanged. A passing result means only that a measured step met the
bounds for that fixture and pinned build; it is not a general
accuracy, elapsed-time, clinical, or native portability guarantee.

For this published **fixed** model only, the sampler optionally accepts
`--policy known-periodic-boundaries`. It rechecks the exact constant
source parameters before injecting short communication guards at the
five known period reset boundaries. The same 251 output points are
retained. This is not arbitrary model event discovery and does not
use the example trajectory to infer the reset times.
Use `diagnose-phase-cs.py` with uniform and phase-aware audited pairs,
including at least one matched base factor. It preserves the same
two regression bounds and reports observed call counts separately
from execution times. No passing case implies an accuracy or clinical
claim beyond this exact bounded calculation.

### Rebuild the private reference from exact library commits

`build_native_component.py` accepts local Git directories for the
pinned Modelica Standard Library, Physiolibrary and its required
companion dependency. Provide a locally trusted OpenModelica 1.27.2
executable, its approved SHA-256 and tool home. The private command
uses exact committed objects rather than dirty worktrees, repeats
the generated direct program, and exports the fixed FMI 2.0 CS
component into a new private directory. It does not fetch models,
install software or publish the directory.

`verify_native_build.py DIR --expect-manifest-sha256 SHA` checks the
trusted capture, compiler metadata, units, artifact identities and
direct numerical trace without executing the compiler or either native
model. An FMI build can include a different GUID and timestamp even
when independent rebuilds yield identical numerical observations.
This workflow does not adopt a license or authorize redistribution,
and does not qualify medical use.

### Optional fixed reference through the Rust backend

The local adapter accepts `windkessel-reference-check-stdin` and
`windkessel-reference-run-stdin` with this literal request (tab-separated
setting). The only other setting is `uniform-fine`.

```text
simumonde-windkessel-reference-stdin-v1
setting	known-phase
```

Preflight opens no native files. Native run mode takes six explicit
operator values: Python, the trusted `windkessel-local-worker.py`,
the approved local FMI artifact, its trusted digest, the optional
FMPy directory and the local library directory. Rust independently
checks the complete fixed observation grid, declared units, and the
reference conductor relation. Refusals return no partial results.
This is not a general Modelica runner, a new physiological provider,
or an endorsement of this educational model for patients.

Use `windkessel-reference-compare-stdin` to compare against an
independently captured direct run of the **same approved artifact**.
After the six native arguments, pass the private build directory and
the trusted SHA-256 of its `private-build.json`. The bound direct
capture is validated first. Rust separately verifies both complete
time grids and compares both unchanged numerical tolerances. Exit
status 1 is a completed measurement outside the bounds; 2 is a
refused or incomplete comparison. Neither status 0 nor status 1 is
a clinical claim or a general validation of the FMI transport.

### Recheck the installed Linux Rust package

Build the standard private Linux API runtime from the exact selected revision
using `scripts/package-p01-api-runtime.py`. Then build
`scripts/p01-offline-kit.py build --with-windkessel` using that runtime, its
approved SHA-256, and the same revision. The optional helper set is tracked
source only. The private kit includes the standard Rust executable archive;
it does not contain any FMU, vendor bindings/libraries, or direct captures.

On the Linux test host, run the trusted checkout's
`scripts/run-windkessel-kit.py --kit ... --kit-sha256 ... --expect-revision ...
--request ...`. The no-execution preflight takes no vendor paths and checks
the installed Rust command. For native comparison, add `--execute --fmu ...
--fmu-sha256 ... --bindings ... --native-libraries ... --direct ...
--direct-sha256 ...`, using separately approved local inputs and digests.
`--direct-sha256` is the independently known digest of the private build
manifest, not the CSV. These operator-selected native modules run as local
code; do not use untrusted inputs. Each independent Rust process compares 251
observations of the exact fixed fixture. The command accepts only identical
comparison summaries from two runs, with unchanged numeric bounds. It is not
a solver checkpoint, patient model, or clinical validation. An optional
`--receipt ...` creates a new local file only; it is not publication.

### Independent formula for the measured fixed component

Agreement between OpenModelica and the exported FMI model can miss shared
error. The fixture uses constant-density water, a linear storage and an
ambient pressure sink. Its ideal prescribed inlet is split between two
upstream parallel branches. At the observed storage their two flows sum
to the prescribed inlet. For gauge pressure `p`, the observed dynamics
are therefore `C * dp/dt = q_in - G * p`; outlet flow is `G * p`.
The analytic checker divides the authored inflow mass rate by density,
integrates each fixed sine segment analytically, and independently checks
both direct and FMI wires on the full observation grid. It does not derive
initial values or any parameters from those wires. It does not check the
internal flow split, inertial branch, or any clinical quantity.

Use `verify_windkessel_oracle.py --direct ... --fmi ... --direct-wire-sha256
... --fmi-wire-sha256 ... --fmu-sha256 ... --direct-manifest-sha256 ... --mode
known-phase` with independently approved wire digests and the trusted fixed
artifact identity. The direct wire is prepared by `windkessel-direct-wire.py`;
the FMI wire is from `windkessel-reference-run-stdin`. The two modeled
outputs remain subject to the original FMI error bounds. The stricter
comparison for direct output is local to this fixed reference. This check
loads no native code: trusted digests link supplied files, not authenticated
laboratory observations. Its success is neither a vendor runtime receipt
nor a patient model or clinical validation.
