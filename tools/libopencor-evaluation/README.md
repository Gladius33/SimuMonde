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
