# Optional native CellML reference

This adapter evaluates two bounded, dimensionless exchange cases through
the [libOpenCOR release v1.20261113.0](https://github.com/opencor/libopencor/releases/tag/v1.20261113.0),
its libCellML parser and its native solvers. Rust checks the complete
CVODE and RK4 traces against the independent closed form. The model
contains only a conservative pair of abstract quantities. It does not
accept arbitrary CellML, external imports, patient data or interventions.

Use the explicit shared study router, `engine libopencor-1.20261113.0`.
Preflight checks the request without running or discovering a provider.
A native run needs three operator paths: an absolute Python 3.12
executable, the exact worker source, and the private wheel extraction
directory. Start with the signed release above; for Linux GNU x86-64 the
published wheel SHA-256 is
`0f1162c2137a1a86a0de6dcb562d9cd0b0ad75a6fe6f5cd2170560fe0d3e275e`.
Rust tests on other platforms exercise only the portable request and
preflight. Neither vendor assets nor any third-party model is bundled.

This adds a genuine route for bounded CellML reference calculations,
not clinical pharmacology, disease progression, or authorization to
distribute a vendor library or a published CellML model.

## Independent local model provenance check (does not run a model)

An optional audit/snapshot path starts from a reviewed local directory and
independently kept manifest. The JSON manifest has exactly `schema`
(`simumonde-local-cellml-bundle-pins-v1`), `root` (the entry filename),
and `sha256` (a map of every reachable filename to its exact digest).
It rejects unlisted or unreferenced files, cycles, redirected paths,
absolute/URL imports and XML external declarations. Only a flat UTF-8
CellML 1.1/2.0 closure is in this bounded profile.

```sh
python3 -B audit_local_cellml_bundle.py ./private-stack --pins ./trusted.json
python3 -B seal_local_cellml_bundle.py ./private-stack --pins ./trusted.json --seal-to ./private.model
python3 -B seal_local_cellml_bundle.py ./private.model --pins ./trusted.json --verify-sha256 SNAPSHOT_SHA256
python3 -B preflight_local_cellml_bundle.py ./private.model --pins ./trusted.json \
  --snapshot-sha256 SNAPSHOT_SHA256 --local-wheel ./REVIEWED_LINUX_WHEEL.whl
```

The snapshot can contain complete third-party model source. Keep it private
unless the rights for **all** included files are established; the tool
does not determine authenticity, provenance, usage rights or licensing.
The optional Linux parser receipt reports only accept, warnings or refusal
for the exact libCellML front end. Neither Rust study routing nor numerical
integration is invoked. No prediction, patient modeling or clinical
coverage is inferred. The tool requests no downloads and has no library
fallback; it is not a network sandbox for arbitrary native code.

## Reviewed local mathematical time-series route

When an operator independently reviews a mathematical model and explicitly
pins both its sealed snapshot and a separate channel profile, the shared
Rust study router can now request an actual bounded series. Select
`libopencor-reviewed-series-1.20261113.0`; it never becomes a default
provider or accepts XML, paths, patient characteristics or intervention
parameters from the client request. A syntax check starts nothing.

The client supplies the reviewed profile digest, grid in milliseconds and
ordered requested channel labels with units. The profile points to exact
already sealed model and capture digests, approved horizon up to 4 s,
one or more exact native state paths, output unit and numeric scale, bounds
on exposed values, and an approved numerical discrepancy bound per channel.
Supported output labels use explicit units `dimensionless`, `pa`, or `l`.
Every differential independent variable in the sealed closure must use
the built-in CellML `second`. Matching a numeric solver grid does not itself
prove a physical time unit. A native minute or an unverified clock
is refused before solving; it is not silently interpreted as seconds.
There is no guessed unit conversion or normalization.

The host accepts seven explicit local arguments in this order: Python
executable, reviewed worker source, sealed model, independent capture pins,
reviewed profile, independently expected profile SHA-256, and the exact
private vendor wheel. The input and operator profile digests must match
before the worker starts. The worker verifies all pinned bytes and uses
the chosen model independently with CVODE and RK4, publishing nothing on
missing outputs, warnings, divergence, or a shape/time-grid mismatch.
This specific native runtime is only verified on Linux x86-64.
The Rust route checks the finite full trace and exposes both numerical
approximations, not a medical assessment or validation of a source model.

### Explicit initial settings for reviewed direct CellML models

The separate wire family `simumonde-cellml-reviewed-initial-series-request-v1`
uses the same host and paths. Its reviewed profile schema is
`simumonde-cellml-reviewed-initial-series-profile-v1` and adds an `initial`
map of authorized aliases. Each item records the exact `component`,
`variable`, `unit`, `cellml_units`, `min_micros` and `max_micros`.
The original source is unchanged. The client sends up to four distinct
`initial-micro<TAB>alias<TAB>unit<TAB>signed-integer` lines before the
observations, where the integer encodes millionths. The only supported
initial units are built-in `dimensionless` and an exact model inverse
second (`per-sec`). There are no implicit values, duplicate settings,
converted units, mid-run changes, imported setting targets or patient inputs.

Before invoking native code, all authorized selectors must resolve
unambiguously to explicit finite decimal initial values in the exact
single-file reviewed CellML 2.0 model. Both native runs check for warnings
and read back every requested setting at time zero. Only then can they
publish a full bounded trace with exact applied-setting receipts. Some
native APIs warn about and skip unknown changes while applying other
changes, so solver success alone is not accepted. The original observation-
only mode continues to accept its own versioned scope, without silently
falling back from this one.

### Fresh segment on a reviewed absolute clock

The separate client family `simumonde-cellml-reviewed-offset-segment-request-v1`
requires `segment-start-ms<TAB>positive-integer` before the grid. A separately
pinned `simumonde-cellml-reviewed-offset-segment-profile-v1` adds
`clock` with integer `min_start_ms` and `max_end_ms`. The start, full end
and per-segment duration must all remain inside the reviewed bounds (at
most 4 seconds per segment and an absolute ceiling of 60 seconds). The
client supplies each reviewed initial setting for the new segment as
before, and receives explicit applied-setting receipts and absolute
sample times, never local times starting at zero.

This is a new bounded native solve, starting with the explicitly supplied
initial values at the selected time. It does not resume a checkpoint,
recover solver internals, stitch runs automatically, or prove that model
hidden state matches another trajectory. A time-dependent authored model
is used to distinguish true absolute time from a reset, numerically; no
clinical pathway, intervention, or patient semantics are inferred.

### Preflight one explicit mathematical hand-off

`cellml-feedforward-check-stdin` is a distinct, experimental local contract.
It verifies a bounded two-model plan without opening an engine or accepting
runtime paths in the document. The first model must finish exactly at the
specified hand-off, and the second must start at that same absolute time.
This version admits only an explicitly named dimensionless output to an
explicitly named dimensionless initial value. Each model needs a different
reviewed-profile digest. It does not infer a unit conversion, compare
treatments, perform feedback or bypass either model's operator approval.

The schema tag is `simumonde-cellml-feedforward-request-v1`, followed by
these tab-delimited lines in order:

```text
source-profile-sha256   SOURCE_PROFILE_HASH
target-profile-sha256   TARGET_PROFILE_HASH
source-grid-ms   STEP   COUNT
handoff-ms   SOURCE_STEP_TIMES_COUNT
target-grid-ms   STEP   COUNT
source-observe   CHANNEL   dimensionless
target-initial   SETTING   dimensionless
target-observe   CHANNEL   dimensionless
```

The separate `cellml-feedforward-run-stdin` entry accepts exactly two sets
of seven operator arguments, source followed by target, in the same order
as the reviewed runner. The caller cannot supply a path inside the request.
The two solvers must agree on one signed micro-unit bin at the actual
terminal source sample. A value within 0.00001 micro-unit of a rounding tie
is refused. There is no clamping. The target starts a fresh model solve at
the explicit absolute time, with its approved initial setting populated by
that transferred value. It is not a native checkpoint or feedback. The
validated source stays private to the operation until the second trace
also verifies, with a different snapshot digest. Either failure emits no
trace.

Use the explicit `simumonde-cellml-feedforward-contrast-request-v1`
schema, with one final `unlinked-initial-micro` line and a signed fixed
integer, for a control without the transferred value. The control must
use a different fixed value accepted by the same reviewed target model.
It starts at the same time and uses the same grid and observed output.
Both target traces are included, and the reported start/end differences
are the signed transferred-minus-control values, per solver. The output
contains no ranking, recommendation or medical interpretation. Control
failure or an unauthorized initial value suppresses the entire report.

The shared `local-study-catalog` declares this explicit route as
`libopencor-reviewed-feedforward-1.20261113.0`. Use the usual outer
study envelope, then either feed-forward request schema. Only this
route declares `no-fallback-explicit-scalar-feedforward`. Requests
sent to a single-model route, Pulse, or an unspecified provider do
not switch engines or blend any state.

### Verify a saved two-model result offline

The Rust `cellml-feedforward-audit-stdin` command checks a bounded saved
result against its exact request and two independently supplied model
digests. It verifies both complete grids, the solver-agreed transferred
value, and, when present, the fixed control and recomputed start/end
differences. It starts no provider and cannot prove an output came from
the declared solver.

For ordinary local files, run `python3 verify_cellml_feedforward_receipt.py
--help`. The helper requires separate SHA-256 pins for the installed Rust
auditor binary, the request, the result, and both model snapshots. It stages
only a verified auditor binary, supplies the pinned inputs and emits a
small structured receipt. The original model files, native SDK, wheel,
solver and patient data are unnecessary. Hashes bind bytes, not authors or
clinical validity. Do not treat this as a sandbox for an untrusted auditor.

### Strict direct observations in litres

The reviewed-series route also accepts
`simumonde-cellml-strict-volume-observation-request-v1` with exactly one
`observe … l` line and a separately pinned
`simumonde-cellml-strict-volume-observation-profile-v1` profile (scope
`direct-built-in-litre-no-scale-no-clinical-use`). Unlike a general
reviewed channel labeled `l`, this must point to a direct CellML 2
state declared using the built-in `litre` unit, in one sealed model
without imports and with a scale of exactly one. This follows the
[CellML 2 normative unit definition](https://www.cellml.org/cellml/2.0),
not an inferred alias or conversion. The numerical bounds are reviewed,
nonnegative, and limited to 2,000 L. This is a mathematical observation,
not an organ model.

For a separately reviewed initial setting, the literal wire unit `l`
admits a nonnegative integer count of micro-litres. The selected variable
must be declared with the unmodified built-in `litre` unit, with the
source default and request inside the operator's reviewed range.
The two solvers must read back the initial value. Any accompanying litre
observations are checked for direct unscaled declarations too. Alternate
spellings and units derived from millilitres are not substituted.

Use the explicitly different `simumonde-cellml-feedforward-volume-request-v1`
or `simumonde-cellml-feedforward-volume-contrast-request-v1` schema
to pass a volume. The observation, target setting and target observation
must all name the literal unit `l`. Independent direct CellML declarations,
two privately pinned models and solver-consistent quantization to
micro-litres are required. No scaling, aliases, conversion, negative
physical volume, volume conservation across domains or feedback is inferred.
The common route and offline verifier retain the unit in the recorded
handoff. Existing dimensionless inputs and receipts remain separate.

For this strict volume contract, the solver's numerical grid is not
evidence of physical units by itself. Before either solver starts, the
sealed CellML source must declare one direct differential time variable
with the built-in `second` unit. Models using minutes, milliseconds, a
custom unit alias, no declared clock or multiple clocks are refused;
we do not reinterpret a native numeric minute as a second. This check
also applies when an initial litre setting is selected without a litre
observation.

### Explicit one-way two-provider volume adapter

The distinct local study route `pulse-4.4.0-to-libopencor-reviewed-volume`
uses a caller-supplied fictional Pulse observation request and one
separately approved CellML volume setting. Pulse alone owns the example
physiology. The receiver can be an unrelated inert mathematical
reservoir; this adapter gives its numerical output no medical meaning.

The request is `simumonde-pulse-cellml-volume-transfer-request-v1`, with
these tab-delimited rows in order:

```text
boundary-ms   EXACT_SOURCE_DURATION_MS
target-profile-sha256   REVIEWED_TARGET_HASH
target-grid-ms   STEP   COUNT
target-initial   SETTING   l
target-observe   CHANNEL   l
source-begin
…complete simumonde-synthetic-observations-v1 request…
source-end
```

The embedded request must select only `tidal-volume` and use the explicit
`none` action. The operator supplies Pulse's executable and technical data
directory, followed by the seven reviewed CellML arguments. No client
path, missing observation, model substitution, feedback or restored
native state is allowed. The ending source clock must match the requested
boundary; one integer-space conversion maps recorded mL to microlitres,
rounding to nearest with ties even. The absolute start and effective
initial value are checked by the target's existing reviewed worker.
The receiver must declare a direct built-in second clock. Failure on either side emits no result.

The offline `cross-provider-volume-audit-stdin` entry accepts an ASCII
envelope beginning `simumonde-pulse-cellml-volume-transfer-audit-v1`. Its
next line is `target-bundle-sha256<TAB>INDEPENDENTLY_KEPT_DIGEST`; after
`request-begin`, paste the complete common route request, then
`result-begin` and the complete common route result. It checks the source
identity and boundary, exact conversion, target identity, initial
setting and ordered grid. It starts neither native engine and cannot
authenticate who produced the original trace.

### Optional explicitly reviewed model clock

The separate `simumonde-cellml-volume-clocked-observation-request-v1`
inserts a `model-clock<TAB>second` or `model-clock<TAB>minute` row after
its pinned profile digest. The separately reviewed
`simumonde-cellml-volume-clocked-observation-profile-v1` repeats that
choice as `model_clock`. In the sealed direct source, the independent
variable must be the same clock, either the built-in second or the exact
local `minute` unit declared as 60 seconds with no other factor. The
worker sets both solvers on that native scale, while all request and
receipt timestamps remain physical milliseconds. The trace declares
the checked clock and ratio separately. The original strict route
continues to require seconds and never falls back to this variant.

The separate clocked segment request and profile are
`simumonde-cellml-volume-clocked-segment-request-v1` and
`simumonde-cellml-volume-clocked-segment-profile-v1`. Here the clock row
precedes the physical `segment-start-ms` row. Exactly one reviewed litre
setting and one litre observation are required. The approved clock window
and the emitted timeline refer to physical milliseconds regardless of
the model's local clock. The worker starts a fresh segment and confirms
the effective initial value; it does not restore a native checkpoint.

Use the separately named `simumonde-cellml-feedforward-clocked-volume-request-v1`
(or its `clocked-volume-contrast-request-v1` counterpart) for two
independently reviewed volume models with explicit clocks. Insert
`source-model-clock` and `target-model-clock` rows, in that order, after
the target grid and before the observation selectors. The models may
choose different supported clocks; the transfer still occurs at one
physical instant. The offline audit checks each model's clock and ratio
against the request and its existing model digest. The seconds-only
route remains separate. These clocks and volumes are numerical model
inputs, not evidence of physiological state sharing or treatment effect.

For local files with independent digests, the helper
`verify_cross_provider_volume_replay.py` runs the offline Rust audit
with a temporary copy of the exact host and pinned request, receipt and
target bundle identity. In this mode it needs neither provider's
installation, does not contact a service, and verifies integrity and
arithmetic rather than authentic source or clinical validity.

With `--fresh`, an independent
`simumonde-two-provider-volume-native-inventory-v1` JSON digest and all
nine native paths are required. The exact inventory contains `schema`,
`pulse_binary`, `pulse_manifest`, the four `cellml_bundle`,
`cellml_capture_pins`, `cellml_profile`, and `cellml_wheel` digests,
`cellml_python`, and the six `cellml_worker_files` digests. The CLI
paths separately specify local inputs, never paths taken from a saved
result. It first verifies the offline audit, then stages the exact
ordinary assets and only the pinned Pulse manifest members. It reruns
both providers from the initial request and requires an unchanged
result. This is not a native state restore, authentication, or an audit
of operating-system and interpreter dependencies.

Use `--output` to retain the exact compact JSON as a new private report.
The tool refuses to replace an existing report, even one containing the
same bytes. It writes nothing on a rejected audit or mismatched replay.
Publication requires a local directory with hard-link support. The
result records equality of these specific byte snapshots on rerunning
a fresh technical experiment; it does not publish vendor data, recover
hidden state, or make a clinical or power-loss durability claim.
