# Standalone ordinary household example

Build with only the three required simulation features:

```sh
cargo build --locked -p simumonde-agents --no-default-features \
  --features navigation,behavior,social --bin simumonde-social
```

The example requires no economy, legacy gameplay needs, network, or graphics.
It declines to run if compiled with either the economy or physiology feature
to keep its checkpoint semantics independent. Run each command as a separate
process (on Windows, use the corresponding `.exe`):

```sh
target/debug/simumonde-social init household.bin meeting
target/debug/simumonde-social advance household.bin 1
target/debug/simumonde-social status household.bin
target/debug/simumonde-social advance household.bin 5
```

`init` refuses to replace an existing file. Use `absent` for the alternative
initial condition, on a fresh output file. In `meeting`, the first resident's
contact raises the household bond from 74 to 75 and the second resident chooses
the partner's home in the same tick. In `absent`, the bond stays at 74 and the
second resident chooses a point in the park instead. This is a fixed two-resident
starting setup; both residents' decisions and motion are evolved by the real
scheduled runtime, not printed from a fixture.

The output is tab-separated status with stable resident IDs, exact simulation
time, coordinates, activity, household bond, and social progress. `status` is
read-only. One `advance` is bounded to 1–240 ticks of 48 simulated seconds each.
Use one writer per checkpoint and a filesystem supporting same-directory atomic
replacement and hard links for no-clobber creation. The file is the native
scheduled household-visit checkpoint: it stores routes, clocks, decisions and
social progress, not the complete historical world or the policies that choose
work and services. The example is not P01 or any medical model.

Run process-level acceptance with:

```sh
cargo test --locked -p simumonde-agents --no-default-features \
  --features navigation,behavior,social --test social_cli
```

The test compares split-process continuation with a single advance, exact
checkpoint bytes and selected tick observations from the archived JavaScript
`meeting` and `absent` cases captured in the iteration 366 fixture.
