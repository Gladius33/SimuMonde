# M01 / G01 — Rust bootstrap candidate

Reference V0.4.126, iteration 127, SHA256 0374af4cd519e4f7ca418e4195db2d2531a28514716848392260219ad1cf23ab verified against sidecar; original V0.4 not mounted. 123 files (14 src, 69 tests including benchmark, 18 outils, 9 docs, other launcher/config/UI files). No obvious private-key/token patterns in initial scan; full publication audit pending. Reference import script intentionally keeps extracted code out of Git until review. No new JS runtime development.

Local verification: 320/320 Node tests (5114.539 ms), smoke backend PASS; nine scheduler trace rows generated from reference. Rust toolchain absent locally; compilation, formatting, clippy and tests must be confirmed by CI. Counter remains 127 pending verified delivery. No Pop!_OS browser test. No new license or third-party dependency.

## Partial scheduler port
API Rust only, no ABI yet: internal strongly typed component, std-only, fixed-step clock with debt/gap/catch-up counters, pause/reset, invalid config/time errors. No external scheduler dependency needed for this small algorithm; Tokio is a runtime wake-up mechanism, not the deterministic clock contract. No performance superiority claimed. Missing: reference wall-clock sample ring, percentiles/averages, overdue metric, callback failure semantics and full-world determinism. Rust stricter invalid input/overflow handling is intentional; compare to reference before parity gate. Fixture columns: now_ms, paused, batch, total_ticks, debt_ms, dropped_ms, gap_events, catch_up_events. Fixture can be regenerated after import using node scripts/generate-clock-fixture.mjs.

## Reference API inventory (route names only)
admissions, command, ledger, liquidation-inventory, liquidation-losses, liquidation-plan, market-accounts, mods, payroll-solvency, places, render, render-stream, save, schema, snapshot, status, wage-arrears (all /api/v1/). Request/response contracts, save JSON v3 fields, journal, 24 Brave scenarios, full mapping of 320 tests and historical branch reconciliation remain pending.

M01 not closed; M02–M07 and P01–P09 remain open; see ROADMAP.md. Next: review/import full reference, validate CI, port scheduler telemetry and RNG, map tests and contracts. Keep hourly schedule active.

## M01/M02 follow-up
Initial CI run 46453118176 failed at rustfmt on Linux (three formatting diffs); Windows/macOS cancelled by fail-fast. Corrected the reported diffs, disabled matrix fail-fast and pinned the observed stable toolchain 1.100.1 and checkout action commit. All Rust validation remains pending on new head until observed. MSRV 1.85 is declared but not validated yet.

Legacy RNG: xorshift32, shifts 13/17/5; seed zero maps to one at construction; exact state restoration is intentionally separate (world save validation still pending). Seven historical seeds and eight transitions each (56), including high-bit values, generated using actual V0.4.126 World.rand(). Three Rust tests cover vectors, normalized fractions and state roundtrip; no cryptographic use. Native API only, zero third-party dependencies. No substitute RNG introduced to preserve legacy behavior. No claim of full-world parity, performance gain or validated state persistence. Original archive absent; historical branch reconciliation (104–118) still required per reference metadata. Scheduler telemetry remains next.
