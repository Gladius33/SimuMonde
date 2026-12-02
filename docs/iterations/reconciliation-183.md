# Functional iterations 182–183

| Iteration | PR | Merge | Qualification |
| ---: | ---: | --- | --- |
| 182 | [#63](https://github.com/Gladius33/SimuMonde/pull/63) | `c7e8067231466b8726d994c407802182c1afca21` | [CI 46986778181](https://github.com/Gladius33/SimuMonde/actions/runs/46986778181) |
| 183 | [#64](https://github.com/Gladius33/SimuMonde/pull/64) | `3bca7c8e6edb68ba41a31b3799184128f6fe623f` | [CI 46986877624](https://github.com/Gladius33/SimuMonde/actions/runs/46986877624) |

PR #63 restores configured building capacity and reports over-capacity. PR #64 rejects scheduler steps that would make the callback's duration zero. The [combined main run](https://github.com/Gladius33/SimuMonde/actions/runs/46987198523) passed 115 all-feature workspace tests on each of Linux, Windows and macOS, with the selective profiles also passing. No change to historical equivalence counts or MVP gates.
