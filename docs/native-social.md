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

## Edit a running household from Rust

The library operation
`MobilityWorld::adjust_scheduled_household_bond(resident_id, delta)`
edits the live pair by its stable resident ID, not an array index. It returns
the previous and resulting bond in 0–100; both members read the same value.
An unknown ID or a singleton returns `None` with no state change. Edits do
not consume random draws, move residents, replace a route or change the
decision deadline. Save them with the normal household visit checkpoint.
The next ordinary decision considers the updated relationship.

The numeric fixture `fixtures/household-live-bond-v0.4.126.tsv` comes from
the known-hash historical archive: at 19:00, two paired residents and one
singleton, deterministic seed 1, no work or service priorities. Archived
cases 221–223 were exercised by checking symmetry, bounds and relationship
serialization, then running the actual world with the bond set to 74 or
75. Only the latter selects the partner's home instead of the park. The
native test matches both two-tick traces and compares exact checkpoint bytes
after a resumed versus uninterrupted stronger-bond run. That evidence is
specific to the independently scheduled social behavior, not all World
decisions or P01.

## Edit a saved household from the standalone command

```sh
target/debug/simumonde-social init edit.bin absent
target/debug/simumonde-social adjust-bond edit.bin 2 74 +1
target/debug/simumonde-social status edit.bin
target/debug/simumonde-social advance edit.bin 1
```

The arguments are the stable resident ID shown by `status`, the bond you
expect to find (0–100), and a signed change (-100 through 100). Both members
share the result, clamped to 0–100. The edit never ticks the simulation or
replans a current route; it persists once under the same single-writer rules
as `advance`. A stale expected value, unknown resident, malformed request or
unreadable checkpoint fails without replacing the file. An unchanged bond
does not rewrite the file. The expectation check is not a multi-writer lock.

`fixtures/household-cli-bond-edit-v0.4.126.tsv` records a fresh Node run of
the known-hash historical archive: at 20:00 the partner starts outside contact
range, the resident applies one of five changes, the world is serialized and
reopened, then one real step chooses an ordinary destination. The native
subprocess test compares clocks, shared bond, seed, second resident's actual
motion and destination, activity and decision deadline. A bond of 75 or 100
sends the second resident towards the partner's home; 0, 73 or 74 sends them
towards the park. This isolates only the historical ordinary social decision;
higher-priority World policies are not part of this demo.
