# Headless numerical check for PhysiPKPD and BioFVM

This local comparison uses the unmodified `Analytic1C_PK_Solver::advance`
from [PhysiPKPD 23e121a16d19](https://github.com/drbergman-lab/PhysiPKPD/tree/23e121a16d1984983578b2710ef9f8dbf6488709)
and the actual one-dimensional solver in
[PhysiCell 1.14.2](https://github.com/MathCancer/PhysiCell/tree/dbd3499250141b27600e91e501c54c46f68f2763).
It only models a unitless scalar. The native method must have no scheduled
events, no cells, no substrate with biological meaning, and no caller
model/config file. It does not evaluate dosing, efficacy or disease.

In a **private** isolated checkout, put the original, version-verified
PhysiPKPD `PhysiPKPD_PK.cpp` and `PhysiPKPD_PK.h` under the exact
PhysiCell source's `addons/PhysiPKPD/src/`. Do not run external installers
or copy those assets into SimuMonde. Use the local source and separate
binary output. This Linux/ELF build only needs the numeric subset:

```sh
c++ -std=c++20 -O2 -fno-fast-math -ffunction-sections -fdata-sections -fopenmp \
  -I"$PHYSICELL_SRC" tools/physipkpd-evaluation/inert_native_probe.cpp \
  "$PHYSICELL_SRC/addons/PhysiPKPD/src/PhysiPKPD_PK.cpp" \
  "$PHYSICELL_SRC/core/PhysiCell_constants.cpp" "$PHYSICELL_SRC"/BioFVM/*.cpp \
  -Wl,--gc-sections -o "$PRIVATE_WORK/inert-native-probe"
```

With a separately trusted hash of that executable, the following verifier
starts two fresh native processes and checks both digests and each scalar
against a separately implemented high-precision oracle. Lines below
contain tab separators:

```text
simumonde-physipkpd-biofvm-inert-v1
initial	8
retention-ppm	875000
handoff-tick	4
```

`python3 tools/physipkpd-evaluation/inert_handoff.py --binary /abs/path/inert-native-probe --binary-sha256 TRUSTED_SHA < plan.tsv`

Each interval first advances both owners, then emits their shared boundary.
At one authored boundary, one quarter of the scalar remaining in the
retention owner moves to voxel 2, using equal abstract volumes. The
interval just completed is unaffected; diffusion starts on the next step.
The control field is independent and all zero. The verifier checks 9 samples
of the scalar, its matched control, the transferred amount and both eight-voxel
fields. It checks debit/credit and field mass; it does not claim that the
retention solver is conservative during its own decay step. Binding output
bytes and checking math do not authenticate an arbitrary vendor binary.

No provider asset, package, licence selection for SimuMonde, output
trajectory, clinical mechanism or patient record is shipped by this check.

### Common Rust study router

The separate route `physipkpd-biofvm-inert-1.14.2` accepts this bounded
plan inside the usual `simumonde-fictional-study-router-v1` envelope.
`local-study-check-stdin` starts no process. The optional Linux x86-64
run takes four absolute/operator arguments in order:
`local-study-run-stdin PYTHON HELPER BINARY TRUSTED_SHA`. The helper is
`inert_handoff.py`; the plan cannot select files or an executable.
The response contains the same cell-free trace only after the Decimal
oracle and both native results agree. Rust independently checks the
causal debit/credit and every implicit finite-difference residual.
Ordinary PhysiCell remains a different route and is not a fallback.
This is engineering evidence for an inert transfer, not a medical model,
concentration, drug response or simulation of a patient.
