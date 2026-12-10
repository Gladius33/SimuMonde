# P01: offline experimental growth audit

This audit is separate from the medical API. It assesses whether a compact curve
family predicts held-out **untreated mouse experiment** observations more accurately
than simple baselines. It does not evaluate interventions, patient trajectories,
human lung cancer, or an organism-level simulation.

Use the authors' [public Zenodo v1 reference](https://doi.org/10.5281/zenodo.3572401)
(`LLC_sc_CCSB.txt`, CC BY 4.0), provided locally, not bundled. The source experiments
are described by [Benzekry et al.](https://doi.org/10.1371/journal.pcbi.1003800).
The offline audit does not replicate that paper's estimation methodology.

```sh
python3 -B tools/p01-preclinical-validation/audit_llc.py /path/to/LLC_sc_CCSB.txt
```

Per mouse, use the first five measurements only; fit on log-volume with a
nonnegative initial slope and compare against exponential regression and last
observation. The candidate grid spans 0 to 0.400 per day, in steps of 0.005. For
each observed time from 1 to 5 days after the last fit measurement, evaluate
absolute log-volume error. Time is measured in elapsed days, not row index;
coverage is reported per horizon, since cohorts differ across horizons. Aggregate
metrics describe this one retrospective dataset; there is no externally held-out
cohort and the within-subject observations are not statistically independent.

| Audit (54 later measurements, 20 mice) | Mean absolute log-volume error |
| --- | ---: |
| Last observation | 0.6362 |
| Exponential | 0.3540 |
| Constrained Gompertz family | 0.3595 |

The constrained family was better at day 1 (0.1691 vs 0.2438; 16 observations)
but not pooled across days or at day 5 (0.6783 vs 0.5421; 10 observations).
Eleven of 20 fits landed at one of the tested curvature limits. This audit does
not support promoting the more flexible family as a default. Before adding a
progression model to the API, use an independent experimental dataset for
replication and set the intended system, prediction horizon and acceptance
criteria in advance. Do not interpret these curves as human-grade predictions
or combine this dataset with an unrelated pharmacokinetic model.

## External test across a different experimental setting

A second [author-published dataset](https://doi.org/10.5281/zenodo.10607753)
(CC BY 4.0; `ebos_data_breast.xlsx`, not bundled) uses breast cancer xenografts
in mice. See [Benzekry et al.](https://doi.org/10.1371/journal.pcbi.1012088).
It is a separate context, not a replication of the same mouse lung protocol.
Only author-labelled vehicle rows and pre-surgery primary tumor volume are
evaluated; the parser does not accept a replacement workbook or read the other
endpoint fields. Two control-labelled rows with nonnumeric markers and eight
with fewer than six positive measurements are excluded. Time is aligned to the
first usable observation for each animal, which does not change model elapsed
times. Coverage and error are reported without individual trajectories.

```sh
python3 -B tools/p01-preclinical-validation/audit_ebos.py /path/to/ebos_data_breast.xlsx
```

| 56 eligible mice, 116 later measurements | Mean absolute log-volume error by mouse | Pooled mean absolute log-volume error |
| --- | ---: | ---: |
| Last observation | 0.3189 | 0.3262 |
| Exponential | 0.2643 | 0.2609 |
| Constrained Gompertz family | 0.2120 | 0.2129 |

The complex model improves the error in this second cohort (19.8% with equal
weight per mouse). In the original cohort the corresponding per-mouse
difference is smaller (0.3384 versus 0.3567), and the pooled error and day-five
error are worse. The two cohorts do not give a stable advantage across metrics
and horizons. Do not select a global default from these retrospective audits.
No treatment, dose, metastasis or human outcome was evaluated.

## Transfer an observed-error envelope without recalibrating on the target

```sh
python3 -B tools/p01-preclinical-validation/audit_growth_transfer.py \
  --llc /path/to/LLC_sc_CCSB.txt --ebos /path/to/ebos_data_breast.xlsx
```

Each animal is forecast using only its first five usable measurements. Its
calibration score is the largest absolute log error across **observed** days
1–5 after that prefix. An animal contributes once regardless of how often
it was observed. The source radius is the observed order statistic at
`ceil(9 × (n + 1) / 10)`, and is unavailable if the rank exceeds the source
sample size. Both directions apply the source radius unchanged to the other
published cohort. The report exposes whole-animal observed-day coverage,
counts by experiment and day, and any target days absent from the source.

This is a retrospective **transfer stress test**, not a guarantee of
90% coverage. The cohorts are not assumed exchangeable; observation
schedules and experimental conditions differ. Unobserved days are not filled
or included in the denominator. The command reports all three comparators
and selects no model. It does not publish per-animal trajectories, read
treatment outcomes, or expose a patient-facing forecast or medical API.

Local run against the two pinned files (coverage counts animals whose
**every observed holdout** point was within the source radius):

| Comparator | LLC → Ebos vehicle: radius / covered | Ebos vehicle → LLC: radius / covered |
|---|---:|---:|
| Last observation | 1.259 / 56 of 56 | 0.765 / 8 of 20 |
| Exponential | 1.147 / 55 of 56 | 0.714 / 15 of 20 |
| Constrained Gompertz grid | 1.275 / 56 of 56 | 0.622 / 14 of 20 |

The high coverage in one direction uses much wider radii. In the other
direction every comparator covers fewer than 18 of 20 animals. Neither
result supports using a cohort-independent default or giving the observed
90%-rank rule a clinical interpretation.

## Do the same animals support the difference across followup days?

```sh
python3 -B tools/p01-preclinical-validation/audit_growth_horizons.py \
  --llc /path/to/LLC_sc_CCSB.txt --ebos /path/to/ebos_data_breast.xlsx
```

The previous transfer audit examines each recorded day on its available sample.
This separate audit checks each pair of days one to five after the fitting
prefix, using only animals observed on both days for within-animal changes.
The unmatched difference of day means is shown next to the matched change.
The two can differ because observation schedules change who contributes.
Unobserved days are never filled. Pairs with no common animals carry no error
estimate. Every comparison is retrospective and descriptive, including the
strata by experiment. No model is selected, no intervention is evaluated, and
none of these results supports a patient-facing claim.

Local run on the two pinned datasets: in the first cohort, 7 animals had both
day 1 and day 5 (16 and 10 observed on those days separately). In the second
cohort, no animal had both (17 and 21 separately), so no within-animal
day-1-to-day-5 comparison is available there. For Gompertz grid from day 1
to day 3 in the second cohort, the mean change within the 5 matched animals
was 0.1732 log-volume units, versus 0.0297 from comparing the two unmatched
day means. These are sample summaries, not evidence that the underlying
growth process changed by that amount or that one model transfers.

## Check whether the ranking depends on how repeated observations are counted

```sh
python3 -B tools/p01-preclinical-validation/audit_growth_robustness.py \
  --llc /path/to/LLC_sc_CCSB.txt --ebos /path/to/ebos_data_breast.xlsx
```

The two models in each comparison use the very same held-out observations
for each animal. A negative comparison-minus-baseline error means the
comparison had lower error on that sample. The report shows equal weights
per animal and per measured point, then the range after omitting one animal
or one entire experiment, without fitting again. The omission range is a
sensitivity check, not a confidence interval. It is absent when an omission
leaves no animals. Exact shared schedules are reported separately for each
cohort; a subset is not a match and an unobserved day is not inferred.
No model is selected, and the audit reads no intervention results or
patient data.

## Freeze one source-cohort curvature before measuring the other cohort

```sh
python3 -B tools/p01-preclinical-validation/audit_growth_frozen_decay.py \
  --llc /path/to/LLC_sc_CCSB.txt --ebos /path/to/ebos_data_breast.xlsx
```

This retrospective check selects one curvature from the same 81-point grid
using only the source cohort's observed followup. The score weighs animals
equally. The selected curvature is then frozen; each target animal still
fits its own intercept and slope from its first five measurements. The
target followup is used only to score. The three comparators use exactly
the same observed target points; a missing day has no error estimate.

| Source → target | Source curvature / day | Animals / target measurements | Fixed source | Exponential | Per-animal grid |
|---|---:|---:|---:|---:|---:|
| LLC → Ebos vehicle | 0.065 | 56 / 116 | 0.1869 | 0.2643 | 0.2120 |
| Ebos vehicle → LLC | 0.080 | 20 / 54 | 0.2572 | 0.3567 | 0.3384 |

Errors are mean absolute log-volume errors with equal weight per animal,
from the two pinned original files. The reduced flexibility improved the
retrospective scores in both directions, for these measurements only.
Both cohorts were already examined in this project; neither is a new,
prospectively held-out study. The decision to try shared curvature is
itself retrospective. The results select no API model, do not fetch or
bundle a study, and do not evaluate treatments or human disease.
