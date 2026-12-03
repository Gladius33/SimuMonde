# Scalable Central scenario (offline, pre-V1)

This separate executable runs the synthetic joined Central scenario on one
native town clock: real regional settlement and procurement, and native
household decisions, movement and Central FIFO sales. It is not a full
World simulation or a legacy import tool.

~~~sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-central-scale
cli=target/debug/simumonde-central-scale
"$cli" init central.sim 1000
"$cli" advance central.sim 1000 1
"$cli" split central.sim central-branch.sim 1000 59
"$cli" status central-branch.sim 1000
~~~

Count is an integer from 2 through 1000. Supply the **same exact count**
on reopen. The native decoder verifies population size, stable resident
IDs and receiving layout; an incorrect count does not resize the town.
Init optionally takes a seed from 1 to 4294967295 (default 351). On reopen
the saved random stream controls continuation.

Advance and split run 1–240 steps of six simulated seconds. Status is
read-only. Split leaves its source byte-for-byte unchanged. Init and
split refuse existing destinations, including symlinks, and publish
with a same-filesystem hard link. Use single-writer local storage with
hard-link support. Advancing twice deliberately advances twice; there
is no command receipt protection.

The initial snapshot has no Central stock and one four-unit Farm wage
claim. The first step reaches the regional period, procures stock and
allows actual sales. JSON reports whole-town totals, the first
resident's stable ID/position, and the count of latest observed moving
slots. The steps_result object is for the current command only; it is
zero on init and status.

This fixed synthetic Central/Farm layout has no alternate market,
clinical service, independent wallet import or external journal. It does
not promise compatibility with arbitrary regional-town or historical saves.
