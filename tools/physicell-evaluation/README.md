# Independent candidate evaluation: PhysiCell tissue-scale fixture

Optional private evidence for one official nonclinical tissue model; not
part of the integrated SimuMonde runtime. See the [PhysiCell source release](https://github.com/MathCancer/PhysiCell/releases/tag/1.14.2)
and the [original methods and validation paper](https://doi.org/10.1371/journal.pcbi.1005991).
This exercise uses the upstream `heterogeneity` sample at the exact
`1.14.2` source revision. It does not import outcomes, patient profiles
or therapies. No component is included or redistributed.

Provide a trusted, locally built executable and its known digest,
and the exact tracked upstream sample configuration. The harness changes
only its bounded execution settings (sample horizon, snapshot interval,
one thread, fixed seed and no graphics). It runs in a fresh private
directory with a fixed input filename; it never exposes the vendor
sample as a service. Vendor source and settings are not bundled.

`verify_fixture.py capture` runs twice and preserves numeric matrix
digests and projected counts, not the volatile XML or raw cell data.
`verify` checks a known receipt digest without running the vendor
executable. `recompute` exercises both isolated runs again and checks
the exact same receipt. No host-independent bit-equivalence guarantee
is asserted. Oxygen numbers are raw simulator scalars, not medical
measurements. This is a technical tissue-scale evaluation, not a
validated model of a cancer or response to a treatment.

## Authored numerical assay

An optional local operation admits two distinct, positive RNG seeds and
a uniform 60-minute fixture observation grid ending at 60, 120 or
180 simulated minutes. A seed changes numerical initialization as well
as subsequent draws; matched experimental or treatment conditions are
not inferred from it. Results express only descriptive differences in
the simulated counts, not measured population statistics.

Use `verify_authored_tissue.py preflight` on a canonical TSV document;
`capture`, `verify` and `recompute` separately preserve the exact
authored request, its lineage and measured snapshot digests. The Rust
CLI also has `tissue-assay-check-stdin` and `tissue-assay-run-stdin`
with `bridge_tissue_stdio.py`. The latter requires an explicitly
trusted local executable, known digest, and the unchanged upstream XML
configuration. It independently checks the ordered sample rows and
difference arithmetic. This route is not an HTTP service or a feature
of the integrated patient model, and accepts no medical input data,
model parameters or arbitrary simulation files.

### Cell-free reflecting scalar benchmark

This optional reference does not use a tissue sample, cells, physical
units, a compound, or biological input. It uses the official 1.14.2
BioFVM source exactly at `dbd3499250141b27600e91e501c54c46f68f2763`;
do not bundle that source or its compiled objects. On Linux x86-64,
compile the small wrapper with a trusted C++17 compiler and the exact
separately obtained BioFVM source:

```sh
c++ -std=c++17 -O2 -fopenmp -I"$PHYSICELL_SRC" \
  tools/physicell-evaluation/scalar_diffusion_probe.cpp \
  "$PHYSICELL_SRC"/BioFVM/*.cpp -o "$PRIVATE_WORK/scalar-probe"
```

The request takes the literal schema below, mode 1 or 2, and an inert
numerical coefficient encoded as 125, 250, or 500. Fields are separated
by tabs. The grid, time discretization and all other controls are fixed.

```text
simumonde-biofvm-scalar-diffusion-v1
mode	1
coefficient-milli	250
```

Use `scalar_diffusion.py capture --binary BINARY --expect-binary-sha256
APPROVED_SHA REQUEST`. It runs that bounded input twice in a fresh private
directory. All 32 values are verified against a 70-digit discrete cosine
eigenmode, the closed inventory and the first-step reflecting residual.
`scalar_diffusion.py verify RECEIPT` does not run the executable and
does not authenticate the provenance of the recorded native values.
The benchmark verifies this numerical coordinate only; it does not
qualify a tissue model.

Use the same binary and receipt workflow with the distinct two-line
refinement request `simumonde-biofvm-scalar-refinement-v1` followed by
`coefficient-milli<TAB>250` (125 and 500 are also permitted).
It checks 104 cell-free values across six numerical grids at final
dimensionless coordinate 1. The joint sequence halves grid spacing and
quarters the time step together, and checks the continuum cosine
reference. An independent time-only sequence holds the 16-point grid
fixed and compares with the exact semidiscrete time solution. The two
ratios are not claims of pure spatial convergence or general-purpose
accuracy. The result remains strictly numerical and non-clinical.

### One-way unitless stock ledger between two numerical engines

`inert_field_ledger.py capture` optionally uses the separately installed
RoadRunner inert reference build. It credits the **rounded cumulative
fraction of one numerical unit** to the first cell of a fixed BioFVM
grid. These are grid cells only, not biological cells. It advances the
existing field before crediting new stock at each grid boundary. The
donor trajectory remains independent and there is no feedback or
state transfer other than the explicit scalar credit.

Use the same pinned upstream/compiler as above to build
`inert_field_ledger_probe.cpp` rather than the scalar probe. Pass the
resulting trusted binary and approved SHA-256 with `--field-binary`
and `--expect-binary-sha256`, respectively. The request is two
literal lines with a tab separating the coefficient key and value:

```text
simumonde-unitless-field-ledger-study-v1
source-coefficient-milli	250
```

The optional coefficients are 125, 250 and 500. Two actual native
repetitions are compared. Independently, a rational reflecting grid
calculation checks all 72 field values, every inventory boundary, and
the meaning of end-credit ordering. Use `verify RECEIPT` without
either native solver to recheck the numbers. This reference does not
map physiology, physical units, a compound, or any clinical quantity.

Rust exposes the same strictly mathematical request through
`unitless-ledger-check-stdin` and `unitless-ledger-run-stdin`. Native run
mode accepts only the existing four RoadRunner operator paths followed
by one separately trusted local field executable. The combined output
is emitted only after Rust has rechecked all nine boundaries, including
the pre-credit reflecting equation, and both stock balances. This is
an opt-in numerical witness, not a medical provider or a change to the
standalone Rust socle.

For the same cell-free ledger, `resume_inert_field.py checkpoint
RECEIPT BOUNDARY` extracts exact binary64 state at an intermediate
boundary from a verified uninterrupted receipt. Use
`resume_inert_field.py resume RECEIPT CHECKPOINT --field-binary PATH`
to reopen **only the field** in two fresh native processes.
The executable digest and input ledger must match the receipt. Every
resumed row, including the boundary itself, must be identical to its
uninterrupted counterpart. This does not resume the source solver,
transfer a model between engines, or assert arbitrary field state or
cross-platform equality.

For a private offline check of the installed build, the separate
`p01-offline-kit.py build --with-unitless-ledger ...` flavor includes
Rust and ordinary source helpers only. It never bundles the optional
native packages, models or fixtures. Run
`scripts/run-unitless-ledger-kit.py` from the exact trusted source
with the kit digest, revision and bounded request for non-native
preflight. With `--execute`, pass `--field-binary`, its approved
`--field-sha256`, `--road-module`, `--python-library`, and an
intermediate `--boundary` (1–7). The kit repeats installed Rust,
cross-checks separately captured numerical results, and genuinely
reopens the field in new processes. It never restores the donor.
This optional technology check is not a release or clinical tool.
