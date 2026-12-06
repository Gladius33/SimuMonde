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
