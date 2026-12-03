# Functional iterations 317–334

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 317–319 | [138](https://github.com/Gladius33/SimuMonde/pull/138) | [47106562317](https://github.com/Gladius33/SimuMonde/actions/runs/47106562317) | `a7df30e2b3fed1ca480ea559ad156fd1260d6512` |
| 320–322 | [139](https://github.com/Gladius33/SimuMonde/pull/139) | [47107228736](https://github.com/Gladius33/SimuMonde/actions/runs/47107228736) | `6ef0a6f2d64aba7507871d9a2b30d1071c17b667` |
| 323–325 | [141](https://github.com/Gladius33/SimuMonde/pull/141) | [47108088382](https://github.com/Gladius33/SimuMonde/actions/runs/47108088382) | `8733dc6a56ed254aeaa198d839a00835ba78155d` |
| 326–328 | [142](https://github.com/Gladius33/SimuMonde/pull/142) | [47108609469](https://github.com/Gladius33/SimuMonde/actions/runs/47108609469) | `87b31957703f8259da90dfc2ada33a599edb1bf4` |
| 329–331 | [143](https://github.com/Gladius33/SimuMonde/pull/143) | [47109124321](https://github.com/Gladius33/SimuMonde/actions/runs/47109124321) | `66008d00cd2ad51e29be1cd68ae54e58081f2b36` |
| 332–334 | [144](https://github.com/Gladius33/SimuMonde/pull/144) | [47110164331](https://github.com/Gladius33/SimuMonde/actions/runs/47110164331) | `89cc3d1104aaf634f79cf4cc6aa8189f49613701` |

[Rust main CI 47110831281](https://github.com/Gladius33/SimuMonde/actions/runs/47110831281):
375 workspace all-feature tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns.

The native Linux operator bundle and offline town commands are tested on an
extract, including reopen and no-clobber behavior. Real town cases account for
both markets and allow indexed non-market wages to fund a purchase. The paid
town command owner replays a retained receipt without changing its later state.
The regional fiscal checkpoint retains one wallet/claim owner and the public
funding/levy observations across a tested day boundary.

A bounded v3 economic projection was run on an actual archived serializer
output. Its native East continuation has an explicit local counter baseline
and requires future operating policy; the old complete World format was not
converted. No saved source or reference archive is included.

Cases 68, 91, 100 and 146 gain partial evidence for unsettled-work guards,
legacy economic field validation, separate market stock, and closure/reroute
continuity, respectively. Full historical scenarios remain unverified.
Inventory: 9 verified, 126 partial, 185 unassessed. Documentation only; no
extra functional iteration or V1 claim.
