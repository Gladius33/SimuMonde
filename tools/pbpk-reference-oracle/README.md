# Independent numerical check of the fixed published PBPK reference

This optional, manually provisioned check does not load RoadRunner again.
It verifies the separately pinned RoadRunner numerical receipt and request,
then parses the deterministic SBML core of the same upstream model with a
separate compact reader. It checks the fixed input hash before XML parsing.
There is no arbitrary model import, medication administration, estimation,
random sampling or patient input.

- Model authors' [pinned source](https://github.com/matthiaskoenig/icg-model/tree/3be43e8d259864d56df9e34e0f19a7dd1a3e5248/models),
  model CC BY-SA 4.0, supplied privately, not bundled.
- The [SBML distrib specification](https://sbml.org/Documents/Specifications/SBML_Level_3/Packages/distrib/)
  distinguishes uncertainty annotations from draws in active mathematics.
  In this fixed file the five distribution symbols occur only inside the
  uncertainty annotations; this test deliberately does not sample them.
  It is not support for a generic SBML core or the distrib package.
- Native Linux reference tested with SciPy 1.17.0, NumPy 2.3.5 and CPython
  3.12. Radau runs at two relative tolerances, alongside independent DOP853,
  on the same half-minute model grid. Each distance compares 328 normalized
  observations over two abstract profiles and four source channels.
  See [SciPy's solve_ivp reference](https://docs.scipy.org/doc/scipy/reference/generated/scipy.integrate.solve_ivp.html).
  CI uses standard-library contract tests only, without privately provisioned
  packages or the upstream model.

```sh
python3 -B tools/pbpk-reference-oracle/compare_native.py \
  --model model.xml --receipt native.json --request request.tsv \
  --receipt-sha256 PIN_RECEIPT --kit-sha256 PIN_KIT --expect-revision COMMIT
```

The acceptance threshold is a normalized absolute difference of 0.000002,
the same as the original numerical receipt; the JSON records each maximum
instead of reporting only success. These checks are independent software
agreement for one published deterministic model and two abstract inputs,
not model calibration against observations, clinical validation, treatment
efficacy, prognosis, or authority to distribute any third-party asset.

## Compare the verified sampled branches offline

The recipient verifier can summarize one named channel or all four in one
pass. It still checks the exact receipt, request, model, ordered samples
and solver agreement **before** emitting any summary. A check-only receipt
cannot provide a contrast.

```sh
python3 -B scripts/verify-pbpk-reference-receipt.py native.json \
  --receipt-sha256 PIN_RECEIPT --kit-sha256 PIN_KIT --expect-revision COMMIT \
  --request request.tsv --contrast all
```

The contrast subtracts reference from alternate on the declared half-minute
model grid. Each solver gets its own summary: signed integrated difference,
positive and negative area magnitudes (splitting linear zero crossings),
and the earliest sampled maximum absolute difference. Areas are in
normalized-ratio model minutes, calculated on straight lines between
samples. They are not a solver's continuous integral or pharmacological
exposure estimate, and do not support treatment or outcome claims.

## Compare anonymously supplied fictional observations

Use the source verifier with a small mathematical target and two independently
pinned native result receipts from the same model, revision and kit. Run it
from the checkout; it does not load a model or execute a solver. A receipt
without a native result is not a candidate. Four profiles with distinct
explicit scales are required. The comparison never searches beyond those
four or labels a profile as a patient.

```sh
python3 -B scripts/compare-pbpk-reference-target.py \
  --target target.json --target-format json --target-sha256 TARGET_SHA256 \
  --source first.json FIRST_SHA256 first.tsv \
  --source second.json SECOND_SHA256 second.tsv \
  --kit-sha256 KIT_SHA256 --expect-revision COMMIT
```

The versioned target accepts 2–32 sorted distinct sample coordinates from the
four declared channels. Report the same maximum permissible absolute
residual in parts per million for every row, and supply anonymous normalized
ratios as decimal strings. The coordinate unit is a half model-minute.
A selected profile means only one of the four supplied candidates agreed
with both numerical solvers within the declared tolerance. Ambiguity,
solver disagreement and absence of an adequate candidate are retained
as distinct results. It is not clinical calibration, interpolation to
another profile, patient matching, or evidence of any treatment response.
