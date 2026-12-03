# Functional iterations 254–265

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 254–256 | [114](https://github.com/Gladius33/SimuMonde/pull/114) | [47092556647](https://github.com/Gladius33/SimuMonde/actions/runs/47092556647) | `acb840ec3edea595369b368b88fdc159644d9d48` |
| 257–259 | [115](https://github.com/Gladius33/SimuMonde/pull/115) | [47093195125](https://github.com/Gladius33/SimuMonde/actions/runs/47093195125) | `c8b552262a021078f3ddf5d87553b514cace4469` |
| 260–262 | [116](https://github.com/Gladius33/SimuMonde/pull/116) | [47093860971](https://github.com/Gladius33/SimuMonde/actions/runs/47093860971) | `12fcc2d5685594a2b9d18d0872200b5b851ec530` |
| 263–265 | [117](https://github.com/Gladius33/SimuMonde/pull/117) | [47094438505](https://github.com/Gladius33/SimuMonde/actions/runs/47094438505) | `64db2d96d4bb1f8b3b8e3f028aaaa5dfbf909516` |

[Rust main CI 47094947993](https://github.com/Gladius33/SimuMonde/actions/runs/47094947993):
283 all-feature workspace tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns.

A sandboxed Linux Chromium run against the native loopback navigation
service observed one movement, then the identical position and tick on replay
after restarting the Rust process, with changed command duration rejected.
That is one native browser scenario, not the 24-case JavaScript reference suite
or full product browser parity.

The bounded composed navigation/market checkpoint persists both sections
at one timestamp, and the household and market-rescue states each have a
separate recovery path. Declarative farm yield and daily levy results reproduce
selected archived observations. Cases 74–78, 141–142 and 216–217 gain partial
evidence; the historical full World, malformed JSON import surface and durable
state mappings are not implied. Inventory: 9 verified, 108 partial and 203
unassessed. This registry update is not a functional increment or a V1 claim.
