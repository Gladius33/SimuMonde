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
