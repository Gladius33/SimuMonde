# Optional Physiolibrary component comparison

This independent Linux laboratory probe is not part of the medical API.
It does not share state, silently switch an engine, simulate a patient,
or validate clinical models or treatments. It uses no bundled vendor source
or binary. Only run a pre-trusted, operator-supplied executable and FMU;
the checksum must come from the trusted build, not from an untrusted upload.

- Candidate: [Physiolibrary v3.0.0](https://github.com/MarekMatejak/Physiolibrary/tree/0ef8b5848b8bd08912a1713d0641b6bb03c3e3b2)
  with its pinned Chemical submodule and Modelica Standard Library v4.0.0.
  Review the [upstream license scope](https://build.openmodelica.org/Documentation/Physiolibrary.UsersGuide.License.html)
  separately if you plan to distribute anything.
- Component: `Physiolibrary.Fluid.Examples.Windkessel_4element`.
  [OpenModelica](https://openmodelica.org/doc/OpenModelicaUsersGuide/latest/fmitlm.html)
  can export it as FMI 2.0 Co-Simulation. Build it outside SimuMonde.
- For a direct CSV reference, request a 5-second run with 250 intervals and
  include `time`, `pressureMeasure.pressure`, `resistance.volumeFlowRate`,
  `resistance.q_in.p`, and `resistance.q_out.p`. The unmodified four-element
  example's resistor equation supplies a mechanical consistency check.
- For an independently produced FMI trace, run the trusted FMU using
  OMSimulator in Co-Simulation mode with a 0.02-second communication step
  for 5 seconds and CSV output. The comparison checks 251 shared points
  within engineering regression tolerances of 1 Pa and 1e-8 m³/s.
  These tolerances do not describe accuracy for any clinical use.

```sh
python3 tools/physiolibrary-evaluation/run-component.py check \
  "$TRUSTED_FMU" --expect-sha256 "$TRUSTED_SHA256"
python3 tools/physiolibrary-evaluation/run-component.py run \
  "$TRUSTED_FMU" --expect-sha256 "$TRUSTED_SHA256" --omsimulator "$ABS_OMSIMULATOR"
python3 tools/physiolibrary-evaluation/compare-component.py "$DIRECT_CSV" "$FMI_CSV"
```

A successful process exit by itself is not evidence that a simulation
produced a complete trajectory. The trace checker rejects fewer than 251
distinct times, wrong units in FMU metadata, absent signals, non-finite
values and mechanical equation mismatches. The comparison separately
rejects missing grid points and excess actual differences. The reduced
vascular example is a candidate reference, not a fully calibrated or
validated model of a person.
