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
