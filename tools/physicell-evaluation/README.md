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
