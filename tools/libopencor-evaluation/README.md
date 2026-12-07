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
