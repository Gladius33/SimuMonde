# Standalone backend: split and resume measurement

On Linux with Python 3 and the already installed Rust 1.100.1 toolchain:

```sh
python3 scripts/measure-native-scenario.py
python3 scripts/measure-native-scenario.py --intervals 16 --chunk 4 --repeats 1
```

The script compiles only the release `simumonde-scenario` binary from
`simumonde-core`: locked dependencies, no default features, Cargo offline,
and a fresh private target directory. It reports the exact observed
compiler/target, binary size and SHA-256, source revision and checkout
cleanliness. It needs no agent or economic fixture, browser, network service
or GNU `time`. Temporary plans and checkpoints are cleaned up.

One generated instruction plan loops eight ordinary register operations
and RNG draws, with one checked assertion. The seed is 3701 and each tick
is 25 simulated milliseconds. A repeated sequence of elapsed intervals
contains both fractional clock debt and zero-tick input. The default runs
64 and 512 intervals, with one discarded warm-up and five observed pairs for
each size. The split path reopens the checkpoint in a new native process
every eight intervals. The reference uses the same keys and intervals in
larger 32-interval native transactions. Both paths use normal durable file
publication. A native `verify` process checks exact agreement, then the
script also compares the final bytes directly and checks that every repeat
produces the same SHA-256. It does not conflate this reference with a path
that performs no checkpoint writes.

The JSON samples separate initialization, advances and exact verification.
CPU is the sum of child user/system times from Linux `wait4`; wall time is
elapsed launch-to-reap (including this measurement's polling and output
gating). For RSS, the script deliberately holds the child at its single
final response and samples post-exec `/proc/PID/status` **VmHWM** just before
the response is released. This avoids treating the Python launcher's
pre-exec high-water mark as native RSS. The repeated-process RSS reported
is the maximum native child high-water for that phase, not the sum of
memory across sequential processes. This requires readable Linux procfs
including per-child executable, status and pipe-wait observation; the
tool refuses rather than substituting an unreliable RSS value.

## Example local observation

GNU Linux x86_64, kernel 6.18.64, AMD EPYC 9V74, nine logical CPUs available,
Python 3.12.16; Rust/Cargo 1.100.1, Rust commit
`20ddd01716a87c0fcf06ae4752d85a4abc15bcdf`. Core source at `bec722f`, run
while adding this benchmark. The binary SHA-256 was
`2a76b9763c0eb782a2702b0256f6917e1e5991b94712a5b83db568a3148ab294`.

| Intervals / ticks | Split / baseline advance processes | Final bytes | Split CPU median | Split wall median | Split peak RSS max | Baseline CPU median |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 64 / 96 | 8 / 2 | 24,071 | 10.914 ms | 17.177 ms | 1,440 KiB | 3.029 ms |
| 512 / 768 | 64 / 16 | 193,285 | 141.503 ms | 183.470 ms | 2,120 KiB | 51.364 ms |

The 512-interval result had SHA-256
`0c2f54cd0336d9aab19ce8749fa51b088195001088454a6d9301a6784618d5ea`;
exact reopen verification had median CPU 5.699 ms and maximum VmHWM
2,468 KiB. Timings are observations, not CI thresholds, machine-independent
limits, power-loss guarantees, or a full-world benchmark. No macOS or
Windows performance is inferred.

Exercise the measurement path and its input bounds:

```sh
python3 -m unittest discover -s scripts/tests -p test_measure_native_scenario.py -v
```
