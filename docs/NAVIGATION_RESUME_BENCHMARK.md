# Scheduled navigation: CPU, memory, and disk continuation

Run the optimized navigation-only benchmark, without a renderer:

```sh
cargo bench --locked -p simumonde-agents --features navigation \
  --bench navigation_resume -- --count 512 --steps 120
cargo bench --locked -p simumonde-agents --features navigation \
  --bench navigation_resume -- --count 6000 --steps 120
```

One process runs one fixed-seed workload. The scenario starts journeys in
both directions with 64 configured buildings, simulates a prefix and saves
it to a real native file. It measures the uninterrupted suffix, releases that
world, then measures recovery into a fresh matching world and replays the
same suffix. Both the restored prefix and the final suffix are checked with
stable 64-bit FNV-1a digests of the typed navigation snapshot. The suffix must
also simulate the same number of per-agent updates. These digests detect
regressions; they are not authentication. Input bounds are checked before
allocating any world: at most 20,000 agents, 2,000 ticks per phase and
20 million agent-ticks per phase.

- Wall time uses Rust's monotonic clock. CPU time is the delta of Linux
  process user + system ticks (`/proc/self/stat`, scaled using
  `getconf CLK_TCK`). At 100 Hz, 0 ms may mean less than one reported tick.
- Memory is the highest Linux `VmHWM` resident-memory report **observed so far**
  at phase boundaries, including the native executable and its allocator.
  It is approximate and cumulative, not the memory allocated by a phase.
  CPU and RSS may report unavailable outside Linux. `grid_logical_bytes`
  separately counts the grid's indexed array payload, not process RSS.
- Save and restore times use the existing bounded native file container.
  The sample used tmpfs, not a physical disk. They do not measure storage
  power-loss behavior. No renderer, other simulation domains, or legacy
  implementation run here; this is not a full-world speed or parity claim.

## Observed single-run samples

Linux 6.18.64 x86_64, cloud AMD EPYC 9V74, nine logical processors exposed;
Rust 1.100.1, optimized benchmark profile, tmpfs, 64 places, 120 ticks per
phase. The benchmark is single-threaded. No CPU pinning; timings can vary.

| Agents | Initial wall / CPU ms | Save wall ms | Restore wall ms | Uninterrupted wall / CPU ms | Resumed wall / CPU ms | Peak observed KiB | File bytes |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 512 | 10.427 / 0 | 0.138 | 0.733 | 5.811 / 10 | 6.935 / 10 | 5,516 | 24,428 |
| 6,000 | 70.068 / 70 | 0.978 | 1.801 | 31.925 / 30 | 31.713 / 30 | 6,640 | 261,132 |

The resumed and uninterrupted digests matched: `5c4a65619cd823e0` and
`c218c2893a138fb5` respectively. The observed one-off recovery cost does
not justify trading away the existing staging/atomic-validation guarantee;
there is no performance threshold or optimization claim.
