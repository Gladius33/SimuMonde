# Functional iterations 266–280

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 266–268 | [118](https://github.com/Gladius33/SimuMonde/pull/118) | [47095082566](https://github.com/Gladius33/SimuMonde/actions/runs/47095082566) | `d179e736b46eec47dab53de0b9f2edc95cac73b1` |
| 269–271 | [120](https://github.com/Gladius33/SimuMonde/pull/120) | [47095701217](https://github.com/Gladius33/SimuMonde/actions/runs/47095701217) | `7780d367d1a2f5b2bc5d49db5f33c3aa97b953fd` |
| 272–274 | [121](https://github.com/Gladius33/SimuMonde/pull/121) | [47096795210](https://github.com/Gladius33/SimuMonde/actions/runs/47096795210) | `8450cf05e35f341f0b55ee56a54f289625b32b73` |
| 275–277 | [122](https://github.com/Gladius33/SimuMonde/pull/122) | [47097527886](https://github.com/Gladius33/SimuMonde/actions/runs/47097527886) | `ad12bade7f01b77dbb9fda970b9d18a3a3ccd1b8` |
| 278–280 | [123](https://github.com/Gladius33/SimuMonde/pull/123) | [47098742038](https://github.com/Gladius33/SimuMonde/actions/runs/47098742038) | `177f19dd303a699be033bc15af92efcfb9e782b6` |

[Rust main CI 47099297041](https://github.com/Gladius33/SimuMonde/actions/runs/47099297041):
305 all-feature workspace tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns. The correction on PR 123 is not an extra iteration.

A Chromium fixture shows actual native Rust movement and payroll committing
together. After later movement and a restart, it receives the original
receipt with unchanged wallet and position. At this revision that scenario
uses the local browser fixture bridge to call the real Rust process.
Two native smoke scenarios are now available; they are not equivalents of
the 24 historical JavaScript browser scenarios.

Household weather is descriptive and survives a scoped visit restart.
Daily taxation and regional procurement have independently verified
continuations; these are not a full World save. Cases 55, 143, 218–220 and 223
gain partial evidence. The checked historical baseline remains 320/320 unit
tests and 24/24 browser scenarios. Inventory: 9 verified, 114 partial and 197
unassessed. This registry update is not a functional increment or a V1 claim.
