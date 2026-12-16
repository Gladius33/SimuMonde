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

## Handoff into a fresh native receiver

```sh
python3 scripts/measure-native-scenario.py --handoff-at 5
```

The optional cut splits a batch if needed. The source process first commits
five intervals, then the native `fork` command opens that published
checkpoint and writes the exact prefix bytes to a new file in a different
directory. This workload has six ticks and 21 ms of debt at the cut.
The receiver reissues the exact last receipt key and input before any new
work. The response must match the original exactly and report a replay; the
receiver's checkpoint identity, size, timestamps and bytes must stay the
same through that retry. After the receiver completes the remaining
intervals, the original checkpoint still has its initial identity and bytes.
The final file is compared byte for byte with the independent 32-interval
reference and reopened by the native verifier.

Each sample reports fork and retry measurements separately from advance
costs. The optional cut does not change the default workload. Its position
must leave at least one interval on each side for every reported size.
Process accounting includes both additional commands and the extra batch
when the cut falls between normal boundaries.

### Exact Linux observation, 16 December 2026

On Linux x86_64, AMD EPYC 9V74, Rust 1.100.1, the 64- and 512-interval
workloads each passed one discarded warm-up and five observed pairs at
`358a44b97e74859dfce4aea7f3a0181ffb2da3f5`. The two workloads independently
produced the same 1,891-byte prefix with SHA-256
`a3cedc3ebdff7b428a1535672f0d9b580be982ba9ecf8180213eb5f0e76f1632`.
The release binary was exactly the same as the one measured without handoff
on the preceding local revision; SHA-256
`da850965d0aa596016d1e2cdd79139af6fdf1c2b700cced5311ce2d174199c99`.
Both measured final checkpoint hashes were also identical with and without
handoff.

| Intervals / ticks | Fork CPU median / peak RSS max | Retry CPU median / peak RSS max | Split advances CPU median / peak RSS max |
| --- | ---: | ---: | ---: |
| 64 / 96 | 0.970 ms / 1,508 KiB | 0.843 ms / 1,484 KiB | 9.848 ms / 1,620 KiB |
| 512 / 768 | 1.083 ms / 1,516 KiB | 0.885 ms / 1,476 KiB | 154.811 ms / 2,304 KiB |

This checks a real native file handoff on one local filesystem. It does not
measure copying over a network, product-scale entities or extensions,
performance under concurrent writers, or recovery after power loss. It
adds a neutral reproducible measurement toward M07-03; it does not qualify
that criterion or the full product.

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
