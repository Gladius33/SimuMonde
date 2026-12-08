# Independent native scenario runner

`simumonde-scenario` exercises deterministic state and events without
loading SimuMonde agents, economy, a renderer, or a World. The existing
`simumonde-clock script` advances the clock only. This runner also applies
a typed workload, checkpoints its state and preserves the exact event
results for retried commands. It is an infrastructure tool, not a medical
model, native module loader or whole-world simulation.

```sh
cargo build --locked -p simumonde-core --bin simumonde-scenario
cli=target/debug/simumonde-scenario
printf '%s\n' 'add 0 2' 'draw 1 100' 'mul 0 3' > example.plan
"$cli" init scenario.bin 50 1 example.plan
"$cli" advance scenario.bin scenario-input-first-01 125
"$cli" advance scenario.bin scenario-input-second-01 75
"$cli" advance scenario.bin scenario-input-first-01 125
"$cli" status scenario.bin
"$cli" trace scenario.bin
```

The example advances two 50 ms ticks with 25 ms left over, then reuses that
debt on the next call. The repeated key returns its original result,
including the exact generated draw and its old state, without rerunning
a step. Use `status` for current state and `trace` for retained receipts in
application order. Each advance reports elapsed input, state after the batch,
and a trace of instructions actually run. No host downtime is simulated.

A plan contains 1–128 lines of `operation register operand` (maximum
16 KiB, blank lines and `#` comments allowed). Its validated typed sequence
is embedded in the checkpoint, runs one instruction per simulation tick
and repeats. Registers 0–3 start at zero:

- `set`, `add` and `mul` use signed 64-bit operands and checked arithmetic.
- `draw` writes a deterministic, noncryptographic sample modulo its positive
  bound (at most 4,294,967,295). It uses the explicit 32-bit seed; zero maps
  to seed one. This is not a statistically unbiased sampler.
- `require` checks that the register equals its operand. A failed
  requirement or arithmetic overflow commits none of that batch: no
  partial registers, RNG, clock or receipt changes.

The timer interval is 1–1000 ms, elapsed input is 0–1000 ms per command,
and the existing scheduler runs up to four catch-up ticks per command.
Use a fresh 16–128-character receipt key for each new command. Reusing an
unexpired key with different elapsed input fails. The file keeps at most
1,024 receipts; do not rely on replaying a key that has aged out.
Register values are emitted as decimal JSON strings to preserve their
full precision. Initialization refuses existing paths. Use a single local
writer and a filesystem supporting hard links for no-clobber creation.
The checkpoint is checksummed, not authenticated or a power-loss guarantee.

## Export and verify causal events

The state and receipts file above is still the only authority. Export a
new, immutable versioned causal projection and consume it independently:

```sh
"$cli" export-causal scenario.bin scenario-causes.bin 873
"$cli" replay-causal scenario-causes.bin
"$cli" replay-causal scenario-causes.bin draw
"$cli" verify-causal scenario.bin scenario-causes.bin
```

Choose a positive stream ID for the exported artifact. The export only
contains committed tick events from the retained receipts, in order; a
retry, a failed command or a successful zero-tick call adds none.
The fixed-step tick is also expressed in exact integer nanoseconds.
Event subjects 1–4 correspond to registers 0–3. Each event points to the
previous retained event in this sequential workload, not an inferred
causal dependency between unrelated models.

The capability contract is producer 1, kinds 1–5 for set, add, multiply,
draw and require. A consumer can replay all events or one of those
kinds. Replay returns the original canonical event results; it executes
no operations. Verification independently regenerates the projection
from the current checkpoint's retained receipts and compares exact
events, clocks, causal references and capability declarations. Export
refuses to overwrite a path. If the scenario has advanced or retained its
history no longer reaches the same events, export a new artifact.
The core trace limit is 4,096 events. This is observation replay, not
another command journal, authentication or an external module capability host.

## Commit a bounded timing workload in one publication

Use `advance-workload` when several elapsed intervals should succeed
together, rather than issuing commands that can leave half the workload
committed. The original instruction plan remains in the checkpoint; this
second file specifies **when** to run it:

```sh
printf '%s\n' 'workload-first-01 125' 'workload-second-01 75' > timing.plan
"$cli" advance-workload scenario.bin timing.plan
"$cli" status scenario.bin
"$cli" advance-workload scenario.bin timing.plan
```

The timing file accepts 1–32 lines of `receipt-key elapsed-ms` in at most
16 KiB. Blank lines and `#` comments are allowed. Use unique keys and the
same 0–1000 ms range as `advance`. The usual per-command scheduler and
catch-up rules still apply. The result lists each actual response and
totals for applied and replayed intervals. The file is read-only input.

Fresh intervals are staged in order and published atomically once with
their original per-interval receipts. A late assertion failure, overflow,
invalid key, or changed retained payload commits nothing. Retrying while
every receipt remains retained replays read-only after reopening. A list
mixing retained and fresh keys is rejected, not applied as a partial
retry. As with individual commands, a key can no longer protect against
reapplication after its receipt is evicted. The final state, trace and
checkpoint bytes match the same sequence of successful individual
commands, and causal event export works unchanged. This is a bounded
offline backend operation, not a workflow across processes or a
power-loss guarantee.

## Fork a published scenario

```sh
"$cli" fork scenario.bin alternative.bin
"$cli" advance alternative.bin alternative-first-01 100
"$cli" status scenario.bin
```

`fork` reads one published checksummed V2 scenario and copies the exact
bytes to a new path. It returns the starting status only after the new
checkpoint is published. Each file keeps its own future state and
receipts; later changes to either do not advance the other. The retained
history is copied, so an old key still replays on either branch. Use fresh
keys for new work. Choose both paths in a trusted, quiescent local
directory and follow the single-writer rules from `advance`.

The fork checks the scenario configuration, register/clock state, and
the typed retained receipts. The oldest retained response must have a
canonical state and consistent event records; its pre-window state
cannot be reconstructed from an evicted receipt. Subsequent retained
intervals are replayed in memory and must reproduce the saved responses
exactly, and the final record must match the published scenario. The source is
not advanced or rewritten. Corrupt or foreign data,
unchecksummed V1, symbolic-link sources, reserved staging paths, and
any existing destination (including a link or the source itself) are
refused. This does not authenticate the file or the unretained history.

## Verify before resuming

```sh
"$cli" verify scenario.bin
"$cli" verify scenario.bin independently-kept-reference.bin
```

This checks the exact published V2 bytes in place using the same typed
receipt and causal event checks as `fork`. It does not create, repair,
promote, or advance anything. Success exits 0 and prints one JSON verdict;
a rejected checkpoint or a different valid reference exits nonzero,
without a success verdict. When supplied, the reference must independently
pass validation and match every checkpoint byte, including the receipt
window. Without a reference `exact_reference_match` is null, not an
assertion about an expected external state.

The verdict includes the number of retained receipts and checked successor
transitions. Below retention capacity the full clock history can be
recomputed; a full window conservatively reports bounded retained-chain
assurance, as prior entries may have been evicted. The check is not
authentication or proof of pre-window history. It reads no staging file
as the published owner.

The process tests close the response pipe to a real advancing scenario,
then verify that the committed result matches a known-good reference and
that the uncertain command can only replay. They also show a late failed
workload preserves the last verified frontier, even with a newer real
checkpoint placed under a reserved staging filename. This is not a
power-loss or physical-media recovery claim.

## Preview a timing workload without reserving it

```sh
"$cli" preview-workload scenario.bin timing.plan
"$cli" advance-workload scenario.bin timing.plan
```

The preview reads and verifies the published native V2 checkpoint, then
stages the same intervals and receipt decisions in memory as the actual
workload command. Its JSON includes the current `source_state`, the
`predicted_state`, retained receipt counts before and after the prediction (including how
many would be evicted), and the exact would-be `advance-workload` response under `workload`.
`would_publish` is false for a workload consisting solely of retained
replays. Invalid or mixed-retention input fails with the same transaction
checks, including a failure in a late interval.

Preview never writes a checkpoint, consumes a receipt key, or creates
another file. It predicts this observed frontier with this input; a later
preview or advance uses whatever file then exists. It is not
a reservation, receipt acknowledgement, or lock against subsequent
changes.

### Compare stopped publications from two executions

`simumonde-scenario compare left.chk right.chk` reads two committed V2 files
without writing either. Both files must pass the typed scenario and retained
receipt-chain checks used by verification. Its versioned scope is
`neutral-published-scenario-v2`. Compare after both writers have stopped:
the command does not synchronize two live writers or select an authoritative file.

`same_execution_state` compares the exact saved step plan, tick duration,
tick count, debt bits, register values and RNG state. Scheduler diagnostics
(including the last batch size) and the ordered retained receipt window are
reported separately. Different wakeup groupings can reach an equal execution
state while diagnostics, replay behavior for old receipt keys and file bytes
differ. The flag compares saved inputs to future scenario transitions, not
the entire snapshot: it does not assert identical diagnostics, command
history, file provenance, or equivalence of the historical World.

### Inspect a stopped writer's explicit stage

`simumonde-scenario recovery-inspect live.chk .simumonde-stage-77-4`
compares only the named committed file and one explicit stage in the same
private, stopped-writer directory. It reports whether each V2 envelope
contains valid scenario state, has an incompatible state type, or is damaged
or missing. An intact unchecked V1 envelope is reported separately. An
intact file from a different native component is not valid scenario state.
A valid stage does not become authoritative when the committed file is
missing. Nothing is searched for, moved, removed or copied. This is not a
lineage or power-loss check. Run normal `verify live.chk` on the committed
file to validate its retained command chain as well before resuming.

### Profile a candidate interval without committing it

`simumonde-scenario profile-advance live.chk 125` validates a stopped
writer's published V2 snapshot and executes the same scenario transition as
a new command against a private copy. It returns the predicted result and
timing summaries for the step callbacks only. Timing does not influence the
result, does not include receipt validation or disk I/O, and is never
recorded in a save or used as a receipt. A failure returns no partial
prediction or timings. No new checkpoint is created. The budget reports
`null` with an explicit status when no callback was measured or the
percentage is not representable. Treat timings as local observations, not a
latency promise.

### Evidence for archived case 251

The exact pinned-v0.4.126 test ran under Node.js 24 and measured one real
scheduled callback. The native Rust test
`archived_case_251_measures_one_actual_tick` makes the same observations:
one callback sampled after an initial anchor and a 100 ms interval, a
nonnegative p99, and a nonnegative p95 budget. This is semantic parity of
the test, not comparison of elapsed times across OSes or a speed claim.
[CI 47327318588](https://github.com/Gladius33/SimuMonde/actions/runs/47327318588)
ran the native test on Linux, macOS and Windows. The separate Linux
installed-scenario check also reproduced a predicted two-step result with
the actual committed result, and replayed the receipt without rewriting.

### Locate the first divergent event between two scenario traces

`simumonde-scenario compare-causal left.trace right.trace` reads two
stopped publications with the known scenario capability and record types.
It reports the common event-prefix length, the first divergent ordinal
(1-based), and a field category or which trace ended first. It does not
display payload values. It validates both entire typed traces before
returning a report, so an invalid suffix prevents even a partial result.
Stream identity and event equality are reported separately; equal events
do not establish provenance, compatibility of different cursor streams,
or equivalence of a historical World. No path is modified.

### Resume only after proving the consumed causal prefix

`simumonde-scenario resume-causal old.trace next.trace 2 set` proves that
the two validated publications agree on all events through ordinal 2 in
the same stream. It returns matching subscribers' later events and the
new tail, including when a filter matches none. Filtering does not narrow
the consumed-prefix check. A changed consumed event, other stream,
invalid payload or unverifiable ordinal stops the whole report. The
consumer is responsible for retaining its trusted old export and applying
its own state and tail together; the command never moves a saved cursor.

### Inspect and select a retained causal window

`simumonde-scenario inspect-causal live.trace` reads the stream, event
count, earliest/latest absolute tick and timing scale of a typed published
trace. It does not disclose event values, or assume completeness because
the first recorded tick is one.

`simumonde-scenario export-causal-window live.chk new.trace 56 3`
publishes a new trace starting at an explicitly retained absolute tick.
The source is validated before selecting the suffix. It refuses to clamp
an unavailable requested tick or overwrite an existing trace. The new
event IDs are local to the selected window; simulated times, absolute
ticks, and payloads are unchanged. `verify-causal-window` checks the
whole selected suffix against its authoritative scenario checkpoint.

`resume-causal-window old.trace new.trace 4 set` supports advancing
between renumbered one-event-per-tick windows. Both must still contain
absolute tick 4 in the same stream and agree on every shared consumed
event through that tick. A changed overlap or a missing anchor refuses
the whole request. No claim is made about history before the overlap,
and the consumer persists its own progress. Use the stricter
`resume-causal` when the entire consumed prefix is still retained.

## Compare two proposed timings without changing the source

`preview-alternatives checkpoint left.plan right.plan` verifies one
published V2 scenario, then evaluates two independent workloads from
that exact state. Each workload uses fresh receipt keys and the same
bounded timing format as `advance-workload`. The output contains the
predicted state and exact workload responses for each side. The
`same_final_execution_frontier` flag compares the instruction plan,
clock tick and debt, registers and random stream, not the receipt
window or scheduler diagnostics.

Neither side is published. A refusal on either side produces no report;
fresh keys are neither consumed nor reserved. This is a local neutral
workload comparison, not a simultaneous read of changing publications
or an evaluation of any medical or economic rule.

The `aligned_samples` array compares actual post-interval frontiers only
at shared cumulative input times. It reports interval positions for
the two sides, and no dummy or interpolated readings. Duplicate elapsed
times are matched in occurrence order: a zero-ms interval can run a
previously owed tick, so two snapshots at the same time need not be the
same. The sampled comparison covers clock, registers and random stream.
An empty array means no comparable sampled boundaries, not equivalence.

Use `preview-paired-checkpoints left.bin right.bin same-timing.plan`
to compare two stopped scenarios under the same workload. They must
start with the same tick size, tick index and exact accumulated debt.
Plans, registers and random streams may differ. The report distinguishes
realized frontier equality from equality that also requires the same
plan for subsequent steps. Two runs may therefore converge at the final
sample without either their trajectories or their plans being equivalent.
Each input must be an independently valid published checkpoint. No
receipt, rule or clock is transferred between the two files.

## Commit a previously reviewed workload under a cooperative lease

Keep the original reference checkpoint and the generated candidate as
separate trusted files. After verifying the candidate, use
`commit-reviewed-workload live.chk reference.chk timing.plan candidate.chk`
only when you intend to change the live checkpoint. It regenerates the
candidate, verifies the complete V2 bytes (including receipts), acquires
the same cooperative directory lease as other guarded writers, and checks
that the live publication still matches the trusted reference byte for
byte. A changed receipt window is stale even when the displayed state
matches. A busy lease, stale baseline or bad candidate does not publish.

After an interrupted or uncertain command, use the same arguments with
`inspect-reviewed-workload`. This read-only command verifies all inputs
and classifies the currently observed publication as the exact reference,
the exact candidate, or different. A different checkpoint does not say
whether the workload ever committed. Use a stopped source for inspection.
The lock only coordinates participating writers, and none of these
commands promises physical-media durability or provenance of supplied files.

### Review a complete workload on another computer

`export-reviewed-workload-bundle live.chk timings.plan new.bundle`
creates one new file without overwriting an existing path. It captures the
exact published reference, the normalized timing rows, and the candidate
including receipts. It needs no economic or medical module. The envelope
is bounded to 16 MiB of payload. Comments and whitespace in timing files
are not transported; the ordered keys and intervals are.

`verify-reviewed-workload-bundle bundle` regenerates the candidate offline
and verifies the exact bytes without access to the original files. The
bundle is not authorization: even a valid bundle must come from a trusted
source and be reviewed for its intended use. The checksum only detects
corruption. `inspect-reviewed-workload-bundle live.chk bundle` reports a
read-only comparison. Only explicit `commit-reviewed-workload-bundle
live.chk bundle` may change the live scenario, under the same cooperative
lease and only if the expected reference still matches. Neither accepts a
bundle as a live simulation checkpoint. No promise of power-loss durability.
