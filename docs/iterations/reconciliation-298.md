# Functional iterations 281–298

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 281–283 | [124](https://github.com/Gladius33/SimuMonde/pull/124) | [47099405315](https://github.com/Gladius33/SimuMonde/actions/runs/47099405315) | `759b7834c927ce673cab003a4fe41ee90b769469` |
| 284–286 | [126](https://github.com/Gladius33/SimuMonde/pull/126) | [47100211289](https://github.com/Gladius33/SimuMonde/actions/runs/47100211289) | `a4f6abb86a4f0007c79bfab5cd3393aa33ffe91c` |
| 287–289 | [127](https://github.com/Gladius33/SimuMonde/pull/127) | [47100934949](https://github.com/Gladius33/SimuMonde/actions/runs/47100934949) | `6ad6a0411493c2569a779ce5ed4532929a36075d` |
| 290–292 | [128](https://github.com/Gladius33/SimuMonde/pull/128) | [47101553444](https://github.com/Gladius33/SimuMonde/actions/runs/47101553444) | `4a358106a9d7dd1dd84822f50d62c7502ea4c793` |
| 293–295 | [129](https://github.com/Gladius33/SimuMonde/pull/129) | [47102105899](https://github.com/Gladius33/SimuMonde/actions/runs/47102105899) | `fa51e6100e24f05deed422254acaae1e71a` |
| 296–298 | [130](https://github.com/Gladius33/SimuMonde/pull/130) | [47102419687](https://github.com/Gladius33/SimuMonde/actions/runs/47102419687) | `71b01dcbefe304e902d2eb5043b5c99a1de964d0` |

[Rust main CI 47103054882](https://github.com/Gladius33/SimuMonde/actions/runs/47103054882):
330 workspace all-feature tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns.

Three targeted Linux Chromium scenarios now run against native Rust:
navigation movement, joined movement/payroll, and road closure/reopening.
For the latter, closing 1–2 yields 1–6–7–2, survives restart, and reopens to
1–2; replay of the old close receipt leaves it open. The browser evidence
does not qualify the entire 24-case historical renderer or a full World save.
Separate native startup checks exercised 250 and 1,000 residents with stable
IDs; they do not implement live resizing.

Partial evidence was added to 113–114, 117–118, 122–123 and 221 for closing
payroll, public residual transfer and shared household purchase respectively.
The native scopes omit complete historical liquidation, historical JSON state
and the entire economy schedule. The historical inventory is 9 verified,
121 partial and 190 unassessed. No V1 or extra functional iteration is claimed.
