# Standalone historical gameplay meters

`simumonde-gameplay-needs` runs the dependency-free historical gameplay
library on its own. Its two abstract 0–100 scores are game rules. This is
not P01, a human health model, advice, or a full historical World import.

```sh
cargo build --locked -p simumonde-legacy-needs --bin simumonde-gameplay-needs
cli=target/debug/simumonde-gameplay-needs
"$cli" init gameplay.bin 28800 4 74
"$cli" step gameplay.bin 28800.1 other
"$cli" step gameplay.bin 30000 rest-at-destination
"$cli" status gameplay.bin
```

The mode is an explicit input: only `rest-at-destination` counts as resting.
Supply nondecreasing finite simulated seconds; one observation advances
at most 86,400 seconds of the gameplay rule while recording the supplied
timestamp. JSON includes integral deltas, scores and decimal IEEE-754
bit patterns for the two fractional accumulators. It uses no wall clock.

For a bounded batch, pass up to 128 two-column observations (32 KiB,
with optional `#` comments) to `run` on standard input:

```sh
printf '%s\n' '31000 rest-at-destination' '32000 other' | "$cli" run gameplay.bin
```

A failing row commits none of that batch. The fixed-size V1 binary
checkpoint stores exact floating-point state with a CRC32 integrity
check (not authentication). `status` only reads, `init` refuses to
replace any existing path, and a valid `step` or `run` replaces its
checkpoint only after a synced staging write. Use one writer and trusted
local files with hard-link support. It is not a command receipt journal
or a power-loss recovery guarantee. The process tests compare every
hunger/energy result and accumulator bit against the archived 13-row
trace, with distinct restarted processes and a one-process batch.
