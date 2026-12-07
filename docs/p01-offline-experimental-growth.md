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
