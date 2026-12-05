# Optional, private Open Systems Pharmacology evaluation

This experiment uses Linux x86-64 native binaries from the official
[OSP R-universe package](https://open-systems-pharmacology.r-universe.dev/ospsuite)
instead of installing R or .NET. It runs one published **synthetic decay
equation**, not a pharmacokinetic model of a patient. The public Rust API
does not route to it, and its state is never coupled to Pulse or BioGears.

Supply the checked `ospsuite_12.4.5.tar.gz` manually and stage it with
`private_osp_runtime.py --operator-archive … --work-dir …`. Supply the
original `S3_reduced.xml` from the official SimModel revision
`a83d48c181038ad303bb63d952e864dc68e03dbc`, under `tests/TestData`. The
program checks its digest, never accepts a user-written model, and modifies
only the two mathematical coefficients and fixed numerical tolerances in a
temporary copy. No upstream binaries or fixtures are part of SimuMonde.

`compare_inert_decay.py --runtime … --upstream-fixture … --reference … --alternative …`
accepts two distinct bounded JSON inputs such as
`{"schema":"simumonde-osp-inert-ode-v1","initial_amount":7,"decay_coefficient":0.25}`.
Both trajectories are from the same native numeric solver, but independent.
They are compared with the analytic solution; no dose, treatment, clinical
effect, patient data, or model portability is inferred. The source projects
state GPLv2; this experiment makes no redistribution decision.

### Optional local Rust entry point

The existing probe exposes `inert-reference-check-stdin` and
`inert-reference-run-stdin` separately from its physiology routes. The
input is the same bounded three-line document for both:

```text
simumonde-inert-reference-v1
reference	7	0.25
alternative	12	1.1
```

Fields are separated by tabs. Preflight requires no files and does not
execute anything. Run mode needs four absolute, trusted operator paths:
the Python executable, this directory's `bridge_inert_stdio.py`, the
private staged native runtime directory, and the original upstream
fixture. The Rust probe starts the worker without a shell or inherited
credentials, bounds the request, reply and process time, and independently
checks both trajectories at all 21 grid points before returning any
result. It does not activate a new medical provider, accept clinical
fields, call any service, or generate treatment estimates.
