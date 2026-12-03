# Native household town scenario (pre-V1)

This executable uses the actual scheduled household owner and one durable
town file. It starts with two residents, an ordinary workplace and two
food markets. It is not the complete world or the separate fiscal/payroll
owner.

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-town
target/debug/simumonde-town init town.bin
target/debug/simumonde-town workplace town.bin close
target/debug/simumonde-town advance town.bin 1
target/debug/simumonde-town status town.bin
target/debug/simumonde-town advance town.bin 9
target/debug/simumonde-town workplace town.bin open
```

The closure releases the scheduled worker. On the first scheduled step, the
other resident's queued purchase is served at the central market. Over the
following steps the first resident reaches and buys from the east market,
with a household transfer. Each successful command emits one JSON state
with simulated time, workplace capacity, the two inventories/accounts,
the household transfer total and both residents' IDs, movement positions,
activity codes and wallets.

Supply an existing compatible file for `status`, `workplace` or `advance`.
Every command starts a fresh process, so the file is the only continuation.
`advance` accepts 1–64 steps of 0.2 input seconds (2.4 simulated seconds
per step at ×1). It stages all requested steps in memory before saving the
whole town file atomically. `status` does not write. `init` refuses to replace
any existing file, including an incompatible one; run it in a trusted local
folder with hard-link support.

The scenario has a fixed layout, population and external inputs. It does
not expose payroll, clinics, other services, a browser interface or general
legacy save compatibility. Commands use a single local writer; do not run
two processes that change the same file concurrently. There is no receipt
journal: repeating `advance` runs additional steps, and recovery after
power loss is not qualified.
