# Native clock release acceptance

From the repository root in a Rust 1.100.1 environment, run:

```text
cargo test --locked --release -p simumonde-core --test clock_release_acceptance
```

The acceptance target invokes the real local CLI, loopback HTTP server, and
loopback HTTP client against the same temporary checkpoint. It verifies that
a dated scripted advance and pause can be read and replayed over HTTP, a new
advance is retained through a server restart, a conflicting receipt is rejected,
and the offline CLI can read and replay the final state. The fixture date is
part of the receipt keys, not a dependency on the system clock. To test
already built executables, set `SIMUMONDE_CLOCK_BIN_DIR` to their directory;
the target uses that directory instead of Cargo's executables.

The target needs IPv4 loopback and a local temporary filesystem with hard-link
support. It uses no external service and does not qualify whole-world state,
legacy HTTP compatibility, or persistence after sudden power loss.

## Build and verify a local bundle

This packages only the native clock subsystem, not a SimuMonde V1 release.
Build all three executables and package the resulting, unchanged binaries:

```text
cargo build --locked --release -p simumonde-core --bins
python3 scripts/package-native-clock.py --bin-dir target/release --output-dir dist-clock --target x86_64-unknown-linux-gnu
```

Use the actual compiler target in place of the example. For a build with
`--target`, pass `target/<target>/release` as the binary directory. The
packager uses `.exe` names for Windows target labels; it does not inspect
binary architecture, sign output, or publish anything. It produces an
uncompressed tar and a separate SHA-256 file. Identical executable bytes
give identical output on repeated runs; this is not a guarantee that Rust
builds on different systems produce identical executables.

Verify the archive against the adjacent `.sha256` file before extraction.
The archive also contains `SHA256SUMS` for the three files under `bin/`.
Extract into a new directory and set `SIMUMONDE_CLOCK_BIN_DIR` to that
`bin/` directory before running the release acceptance above.

## Resume a reviewed publication

After review in a private idle directory, keep a separate V2 backup and run
`simumonde-clock-http live.clock 0 --expect-publication reviewed.clock`. The two
files must match byte for byte before the listener starts. The listener then
tracks its own accepted writes; the writer lease compares the full checkpoint
including retained receipts, not only the tick. A different valid publication
on a write request stops the listener with a distinct 409; a storage failure
also stops it. A busy writer remains a nonterminal 423. The command-line client
does not retry or select another state. Inspect and explicitly review a new copy
before restarting. This does not guard programs that ignore the writer lease,
authenticate the file, recover orphaned staging, or expose a remote service.

## Resume a script after an unknown acknowledgement

Keep a separate V2 snapshot from before the script and retain the original
ordered commands with unique, fresh receipt keys. If two rows are believed to
have committed, inspect without changing or reserving the live publication:

```sh
simumonde-clock script-reviewed-preview live.clock before.clock 2 < commands.txt
simumonde-clock script-reviewed-resume live.clock before.clock 2 < commands.txt
```

The first command reports an exact reconstructed prefix, an already-complete
publication, or a different publication. The second repeats the check under
the writer lease and commits only from the exact prefix. Repeating it can
confirm the exact final publication without rewriting it. A different receipt
history, even with identical counters, refuses the write. This requires the
actual earlier snapshot and original ordered plan; it neither chooses a
recovery state nor infers success from missing or evicted receipts.

## Keep an unsent local clock queue

Put at most 16 operations in a private ASCII file, one per line:
`advance RECEIPT_KEY ELAPSED_MS` or `pause RECEIPT_KEY ELAPSED_MS`.
Every receipt key must be fresh when starting a new queue. The client
never writes this file. You can validate it without a server:

```sh
simumonde-clock-client queue-check < commands.txt
simumonde-clock-client queue-submit LOCAL_PORT < commands.txt
```

Submission parses the entire file before connecting. It asks the explicit
loopback server for read-only clock status; an unavailable or incompatible
status prevents **all** command submissions. After successful preflight
the client sends rows in order and stops at the first missing acknowledgement.
Preflight neither reserves the state nor authenticates which local process owns
the specified port. The submission is not an atomic batch; a prefix may have
committed. The client never reconnects automatically or retries a failed row.
If no preflight succeeded, all rows are still unsent. If one row's outcome is
uncertain, inspect durable receipts and use the exact original pre-script
snapshot where applicable; never infer that an absent receipt proves no write.

To inspect one uncertain row after reconnecting to the intended local clock,
keep the exact original queue and select its one-based row number:

```sh
simumonde-clock-client queue-receipt LOCAL_PORT 2 < commands.txt
```

This validates the entire queue and makes one read-only request. A retained,
exact match reports the command's original tick result; a conflict means that
key belongs to a different payload. `unknown-or-evicted` is inconclusive, not
permission to replay. It works without the writer lease and does not send a
command, resume the queue, refresh the receipt, or identify the server. Use the
original pre-script snapshot and reviewed resume if a write is needed.
