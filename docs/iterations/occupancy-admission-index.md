# M03 building capacity changes and sparse admission

Decision taken 2026-12-02 against Rust base `ab2851b`. The V0.4.126 reference observations in `fixtures/occupancy-multi-v0.4.126.tsv` cover two buildings, FIFO priority after a departure, closure, reopening and swept entry. `fixtures/occupancy-rebuild-v0.4.126.tsv` covers overlapping rectangles. The historical test inventory names sparse admission (185) and saturation after rebuild (163). Both rows require the original assertions for complete parity.

The Rust mobility owner already uses `Occupancy::admit` on actual movement and detours. Expose live capacity changes through this owner and the scheduled world. Reuse its capacity setter, admission queues, geometry and reverse index. Keep a derived ordered set of buildings at capacity or with queued entrants. Both kinds can block admission. This preserves ascending building order and lets the admission path skip free buildings with empty queues. Reconstruct the set after bulk state changes, including checkpoint loading. The checkpoint continues to contain capacities and requests, with counts derived from positions.

The existing standard-library `BTreeSet` supplies deterministic ascending iteration and sparse storage on the supported Rust targets. A dense bitset would reserve storage by building count and require scanning words even when every entrance is free. A third-party geometry index would add build and licence obligations and would still require tracking FIFO priority. No new package, model, asset or licence is required. The benchmark exercises open, sparsely gated and fully gated building sets with fixed input and checks the exact number of crossings refused for each layout. It measures this read-only query on the host that runs it.

## Local evidence

On Linux x86-64, Rust 1.100.1, the workspace with all features passed 106 tests. The isolated navigation profile passed 41 tests. Its release dependency tree contains only the agents crate and its core dependency. Two tests in `tests/building_capacity.rs` exercise live scheduled capacity updates, departure, a FIFO that survives a vacancy, and deterministic checkpoint restoration.

Run `cargo bench --locked -p simumonde-agents --no-default-features --features navigation --bench occupancy_gates` to repeat the measurement. With 4,096 buildings and 20,000 vertical crossings per case, a single local optimized run on an AMD EPYC 9V74 produced the following elapsed times. Setup and output are outside the timed section.

| Closed buildings | Refusals | Elapsed (ns) |
| ---: | ---: | ---: |
| 0 | 0 | 147437 |
| 4 | 16 | 276799 |
| 4096 | 20000 | 200505877 |

These timings cover only the read-only admission query. The full scheduling step also rebuilds grid indices and occupancy and advances agents. The original historical test bodies have not been compared for this change.
