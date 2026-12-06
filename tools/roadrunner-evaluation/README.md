# Optional inert SBML reference

This developer reference checks a closed two-pool numerical transfer
against a separately supplied [RoadRunner](https://github.com/sys-bio/roadrunner)
2.11.0 solver and an independent 70-digit decimal analytic reference.
It generates the entire [SBML](https://sbml.org/documents/specifications/)
model from a bounded numerical grammar. It never imports outside models,
drugs, patient data or URLs. A valid receipt is not a physiological result.

`evaluate.py run request.tsv` requires the optional, separately installed
solver. Save the canonical stdout as a local receipt if desired.
`evaluate.py verify receipt.json` needs only Python and rechecks the
numeric data without the solver. `evaluate.py recompute receipt.json`
additionally invokes the local optional library and compares all bytes.
There is no dependency from the Rust socle or the P01 runtime and no
authorization to publish a third-party binary.

The Rust developer CLI also exposes `inert-sbml-check-stdin` and
`inert-sbml-run-stdin /absolute/python /absolute/worker_inert_stdio.py
/absolute/roadrunner-install /absolute/python-library-directory`.
These paths are supplied by the operator, never in the request or in a
public HTTP route. The Rust subprocess has an explicit local environment,
a bounded request/reply and deadline, and a separate numerical reference.
No library is imported in Rust or selected automatically. This check is
experimental on Linux x86-64.


The local study router accepts the same bounded inert-exchange document
under explicit engine `roadrunner-2.11.0`. Use the usual router envelope
and four trusted operator paths: Python, the checked worker source,
the installed Python module directory, and the Python shared-library
directory. It reuses the same Rust conservation, equation, and time-grid
checks and preserves the verified observations without coupling state.

The private `--with-study-router` kit additionally accepts the separately
downloaded, trusted CPython 3.12 Linux x86-64 wheel as
`--provider-runtime`; supply its expected SHA-256 via
`--provider-runtime-sha256`, and no provider-data argument. The exact
supported wheel is listed by [the upstream PyPI release files](https://pypi.org/project/libroadrunner/2.11.0/#files).
It is verified before bounded private extraction. A compatible local
Python 3.12 host and its NumPy and shared libraries are still required
and are not all pinned in the receipt. Preflight starts no native
engine and uses no wheel. No vendor library or model is bundled.


A second explicit numerical document, `simumonde-inert-exchange-program-v1`,
adds one to five ordered `change-rate<TAB>ELAPSED_MS<TAB>RATE_PER_SEC` rows
after the initial rate and before the sample grid. Each change must be on
a non-final sample boundary and a rate of zero pauses transfer. The
boundary observation is taken before applying the new rate. Continuation
keeps the existing native model state; it does not reset or restore a
checkpoint. The worker emits a separate bounded rate acknowledgement after
its matching sample, and Rust rechecks the full time grid, event order,
conservation and independently integrated exponential. The constant-rate
v1 document and output are unchanged. No compounds, dosing, patients or
arbitrary SBML models are represented.

## Optional Topp reference, separate from the inert router

`topp-reference-check-stdin` and `topp-reference-run-stdin` are dedicated
local commands in the optional Rust API probe, not the general study router
or a network endpoint. They accept bounded authored synthetic subsystem
states for the three equations in [Topp et al. (2000)](https://pubmed.ncbi.nlm.nih.gov/11013117/),
not patient data, medicine doses, or arbitrary models. The reference checks
a control and two fixed abstract parameter changes after the same sample.
Each arm uses a fresh solver, and Rust verifies all rows against an independent
integrator plus the bit-exact common observed prefix. A small negative result
near zero can be a signed residual within the declared numerical bound;
it is not a physiological negative concentration or a missing measurement.

The clock is explicitly `topp-source-model-day`: the [dimensioned CellML
description](https://models.physiomeproject.org/workspace/topp_promislow_devries_miura_finegood_2000/file/0b82d5ca266a6748c3fbab3018862b111484811d/topp_promislow_devries_miura_finegood_2000.cellml)
declares days. The evaluated SBML file uses raw numerical time and the pinned
DisMech export ambiguously labels those numbers hours. The command therefore
does not reuse or convert the generic router's millisecond clock.

Check reads only the document on stdin and takes no operator paths. Run also
takes five explicit absolute local paths: CPython 3.12, the repository's
`worker_topp_stdio.py`, the known RoadRunner 2.11.0 Python module directory,
the Python shared-library directory, and the original `model.xml` from
[the pinned DisMech revision](https://github.com/monarch-initiative/dismech/tree/0870f49b952f6834a98acf37fc7612db4de4caf1/models/BIOMD0000000341).
The worker rejects any SBML bytes outside its pinned SHA-256 before importing
the operator-supplied solver. This path trusts the operator's installed
Python and modules; it is not a sandbox or authorization to trust unknown
code. The existing kit does not bundle this model or provider. The result
does not represent a whole organism, drug exposure, treatment effect in a
person, or clinical validation.

The private `--with-study-router` offline kit also contains the dedicated
`scripts/topp-reference-json.py` adapter and worker. The separate JSON schema
`simumonde-topp-reference-json-v1` accepts only a `topp-source-model-day`
clock, three authored synthetic state values, one bounded sensitivity factor,
an ordered sample grid, and the shared observed sample after which the
abstract changes take effect. It does not accept a generic patient profile or
a named treatment. `compile` emits the Rust request without launching any
program. `check` pins the document and kit and asks the installed Rust
program to verify the contract without importing native libraries. `run` is
explicit and additionally accepts solely the separately supplied trusted
RoadRunner wheel and original SBML file. It returns a receipt binding the
JSON, compiled document, native asset pins, executable and verified result.
No model or vendor asset is included or automatically downloaded.

For exact fixture-scale reconstruction, the same optional Rust probe
accepts a source-bound observation record through
`topp-reference-save-observations-stdin`. Its input starts with
`simumonde-topp-save-observations-v1<TAB>DAY<TAB>REQUEST_BYTES<TAB>TRACE_BYTES<LF>`
and then the unmodified previously verified request and complete result.
Rust verifies the whole trace against the independent numerical reference and
requires a noninitial, nonfinal point on its existing grid. The record
retains the input, reference output, pinned model identity, source day and
the boundary's precise relation to the parameter change.

`topp-reference-resume-stdin` takes the record as input and the same five
trusted local paths as run. A new native worker reconstructs only the
three observed variables and deterministic branch controls. It does not get
the saved suffix. Rust returns the new observations only if their full
suffix is exactly equal to the original verified trace and refuses a
divergence without output. This is not a native solver-state archive,
cross-version guarantee, or ordinary patient-state feature. The operator
should verify a trusted record digest before reuse; this structure is not an
authenticity mechanism. The original JSON run/check client does not perform save or resume.

The optional kit's `scripts/topp-reconstruction-json.py` is the package
entry point for this boundary. `save` binds a previous native JSON receipt,
its original document, an interior source day and the verified kit. It
creates a canonical checkpoint on stdout, and takes no solver or model
arguments. `resume` takes the original JSON and the expected digest of that
checkpoint, the same verified kit, and the same explicitly pinned external
model and wheel. It returns an exact checked suffix receipt, not a second
copy of the full trace; a divergence produces no result. This wrapper
provides no trust service for caller-provided hashes and does not bundle the
model or solver. Save and resume apply only to this fictional metabolic
subsystem; observed-variable reconstruction is not a full native integrator
snapshot or clinical evidence.

Version 2 of the structured request can instead carry two explicit
dimensionless decimal strings: the production ratio and the response ratio.
Exactly one approved mathematical coefficient changes in each independent
alternative, after the common observed comparison sample. The reference
checks both new trajectories and retains the exact authored settings in
the reconstruction record. Version 1 keeps the two original fixed
comparison curves. These settings are numerical inputs for the selected
published equations, not medicines, dosage, recommendations, or validated
effects in people.

To discover the authored input contract without a solution engine, use
`topp-reference-json.py describe --kit KIT --kit-sha256 TRUSTED_SHA256
--expect-revision COMMIT` from the extracted kit. The output is read from the
verified Rust executable, not from an attempted solver run. It enumerates
versions, required input units, each supported numeric bound and the
source-day sampling rule. The receipt pins the declaration bytes, kit and
executable. Provider availability stays unknown and no vendor process is
opened. Use the same pinned kit for checking a separately authored document.

The separate `topp-contrast-json.py` client rechecks a previously issued
fictional result against the same authored document and installed Rust
package. It takes the trusted hashes of the document, result receipt and
kit. It starts no solver and emits only signed per-channel numerical
differences from the matched control at the original sample times and the
first **sampled** nonzero difference, or no difference when the samples
remain equal. This is not interpolation, a clinical threshold or a ranking.
The receipt does not independently authenticate the origin of the previous
result, even if its numerical contents pass comparison.

### Local published PBPK reference fixture

The separate `pbpk-reference-check-stdin` and Linux x86-64
`pbpk-reference-run-stdin` commands compare two fictional numerical profile
scalings for one published ICG SBML reference, outside all physiology routes.
The input has a version line `simumonde-pbpk-reference-pair-v1` and two
tab-separated rows, `reference-circulation-permille` and
`alternate-circulation-permille`, with distinct integers in 850–1150.
No patient, disease, compound, administration, treatment or efficacy input
is accepted. Check takes no operator paths and does not run a solver.

Run requires, in order, trusted absolute paths to Python, the sibling
`worker_pbpk_reference_stdio.py`, installed RoadRunner 2.11.0 module root,
Python shared-library directory, and the original `icg_body_flat.xml`.
Obtain the model from the [authors' repository](https://github.com/matthiaskoenig/icg-model/tree/3be43e8d259864d56df9e34e0f19a7dd1a3e5248/models).
The fixed SHA-256 is
`29f3feccb710c0c4c9e832da89c63b68d8c356809dd12fdc6f1d585d679a0fe9`.
Do not bundle the model (authors' model license: CC BY-SA 4.0) or vendor runtime.

The four source channels in order are venous plasma, arterial plasma, liver
plasma, and the model's liver-cell concentration. Values are normalized by
the numerical initial-state scale, not reported in physical units. Each
fixture has 41 observations on the source model minute clock, with indices
counting half-minutes. CVODE and RK45 agree under the declared numeric
tolerance; exact fresh CVODE repeat and distinct traces are required. This
is a numerical cross-check of one model inside the same solver product,
not independent experimental validation or a patient prediction. The
fixed initial-state perturbation is not an administration event. The
standard simulation API and its default providers are unchanged.

Build the private `p01-offline-kit.py --with-pbpk-reference` variant to
transfer only the checked Rust runtime and Python helper sources. The
model and native runtime are still supplied separately by the operator.
`scripts/run-pbpk-reference-kit.py` accepts the expected revision, full
kit digest and authored input; with no native paths it runs preflight only.
Explicit `--execute --model PATH --road-module PATH --python-library PATH`
runs the installed API twice in disposable directories. The two results
must match exactly and the receipt uses a new file, not an overwrite.

On another machine, the trusted `scripts/verify-pbpk-reference-receipt.py`
can check the separately pinned receipt and input without a solver, using
the same expected kit digest and revision. Use `--require-native` to
refuse a preflight-only record. A checked receipt is evidence of numeric
agreement and integrity, not proof of provenance, a clinical outcome,
or permission to distribute the vendor model.

The same payload is also available through the explicit shared study router.
Use a `simumonde-fictional-study-router-v1` wrapper with the single engine
`roadrunner-pbpk-reference-2.11.0`, a blank line and the unchanged payload.
The general inert RoadRunner identifier refuses this PBPK payload, and the
PBPK identifier refuses inert or clinical input. The private kit now checks
that direct and routed preflight responses, and their two independent native
results, are identical after removing the shared transport envelope. Neither
route activates a provider automatically or falls back to another engine.


`pbpk-reference-describe` requires no paths or stdin. It returns the exact
model pin, profile bounds, time grid and ordered, named normalized channels
with their SBML source IDs. It neither looks for a native solver nor runs
one. The installed kit refuses a binary whose declaration differs from
the offline reader's contract. Pass `--channel` with one of
`venous-plasma`, `arterial-plasma`, `liver-plasma` or `liver-cell` to
the offline receipt verifier to obtain the 82 matched-grid samples for
that series, preserving both algorithms. A preflight-only record cannot
provide samples. The verifier still checks all four channels and both
branches before returning the selected series. The observations are
normalized model ratios, not patient measurements or estimates.
