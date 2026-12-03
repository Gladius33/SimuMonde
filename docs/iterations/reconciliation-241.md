# Functional iterations 236–241

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 236–238 | [105](https://github.com/Gladius33/SimuMonde/pull/105) | [47083743718](https://github.com/Gladius33/SimuMonde/actions/runs/47083743718) | `d9e1c2da110f24b9780c9f3fce8cf281ef8eb095` |
| 239–241 | [107](https://github.com/Gladius33/SimuMonde/pull/107) | [47084692233](https://github.com/Gladius33/SimuMonde/actions/runs/47084692233) | `755449bce0615f7aa10bc87aaa6ebf02e79b9e7d` |

[Rust main CI 47085121330](https://github.com/Gladius33/SimuMonde/actions/runs/47085121330):
241 workspace all-feature tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns.

The native navigation demo now saves to disk and resumes in a new process.
The end-to-end test joins the two traces and compares every byte with one
uninterrupted run. It is a bounded fixture and not a whole-world save or
crash-recovery claim.

The market period applies staffing, payroll and restocking atomically;
a synthetic late supplier failure leaves the period and state unchanged.
Case 198 now has measured 300-second boundary evidence, but remains partial:
this is a native economic subcycle, not the complete archive World.

The sandboxed, reproducible browser runner verified the 17 interface and 7
authoritative JavaScript reference scenarios. This does not qualify an
equivalent Rust UI. Historical inventory remains 9 verified, 97 partial,
214 unassessed. No V1 or new functional iteration is claimed here.
