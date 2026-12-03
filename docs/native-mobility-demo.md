# Native scheduled navigation demo

Run the deterministic four-agent fixture without enabling the economy,
behaviour or physiology modules:

```text
cargo run --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- run 24
cargo run --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- resume 24 8
```

Both commands emit the same tab-separated trajectory: simulation tick and
time, first agent position, movement and destination flags, and home
occupancy. In this fixed scenario the first agent walks 30 units away from
home. `resume` takes the real typed navigation checkpoint at tick 8 and
restores it into a fresh in-memory world before continuing. This does not save
the checkpoint to disk or claim legacy world or other domain parity.

The executable acceptance check runs both modes and compares their output:

```text
cargo test --locked -p simumonde-agents --features navigation --test mobility_demo_cli
```

## Resume across processes

Use a fresh destination in a private local directory. `save` replaces
the selected file if it already exists:

```text
cargo run --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- save demo.nav 8 > first.tsv
cargo run --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- resume-file demo.nav 16 > rest.tsv
```

Append `rest.tsv` after `first.tsv` without adding a separator. Their
combined bytes match `run 24`: only the first command emits a header,
and the resumed output begins at tick 9. The original checkpoint is not
changed by `resume-file`. Missing, invalid or incompatible files return
a nonzero exit and no trajectory. The file restores this demo's native
navigation only; it is not a general World save or crash-recovery journal.

## Frames for a separate renderer

```text
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- frames 24 > mobility.frames
```

This emits tick 0 and one binary frame per subsequent tick on stdout. Read
all fields as little-endian. Each V1 frame starts with the eight ASCII bytes
`SMRFRM01`, then tick (u64), simulation seconds (f64), and agent count
(u32, maximum 100,000). Immediately following are count 13-byte rows:
positive stable ID (u32, increasing), x and y (f32 each), then flags (u8,
bit 0 moving, bit 1 at goal). A reader can compute the next frame offset
without a separate stream index; EOF mid-frame is invalid. No graphics,
world mutation, save state, or legacy render compatibility is implied.

## Transactional navigation commands

A separate native checkpoint format keeps world state, scheduler debt, and
command receipts together. Run the same fixture with durable commands:

```text
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- session-init demo.session
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- session-advance demo.session navigation-tick-01 650
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- session-status demo.session
```

These three commands return JSON. Creation refuses to replace a file.
Advancement accepts whole milliseconds from 0 to 1,000 per command and
runs up to four scheduler ticks. Reusing the same key and elapsed time
returns the original result without moving agents again; changing the
elapsed time for a retained key returns an error. The fixture runs at
100 ms per scheduler tick, which differs from the direct TSV demo. Do
not run overlapping writers on the same session; receipt history is
bounded. The session file is not interchangeable with `save` or
`resume-file`, and does not include other simulation domains.

### Close and reopen a real road

On the same receipt-bearing navigation file:

```text
simumonde-mobility session-route demo.session 1 2
simumonde-mobility session-road demo.session navigation-road-01 1 2 close
simumonde-mobility session-route demo.session 1 2
simumonde-mobility session-road demo.session navigation-road-02 1 2 open
simumonde-mobility session-route demo.session 1 2
```

The graph changes the direct 1→2 route to 1→6→7→2 and restores the
direct route on reopening. These operations do not consume simulation
time, and the closure plus receipt persist together. An old closure
receipt returns its original result after reopening without closing the
road again. Endpoint order is immaterial for the edit; route queries
retain direction. This covers the road state transition of the
historical browser scenario, not its remote/frontend assertions or
the rest of the historical renderer.
