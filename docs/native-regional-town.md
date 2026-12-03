# Joined Central regional town (offline, pre-V1)

This separate executable runs actual resident travel and FIFO service on the
same authoritative Central Market stock, payroll, procurement and treasury
as the regional fiscal engine. Build and run it without a server or browser:

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-regional-town
cli=target/debug/simumonde-regional-town
"$cli" init central-town-before.sim
"$cli" advance central-town-before.sim 1
"$cli" split central-town-before.sim central-town-midnight.sim 1
"$cli" status central-town-midnight.sim
"$cli" advance central-town-midnight.sim 1
```

The fixed scenario starts at second 86399 with an empty Central Market, a
resident just outside its entrance, and a four-unit wage claim from an
earlier employer. The first step reaches the building at 86399.5 and waits
for stock. In the new process at 86400, the wage is paid, ten items arrive
from the farm, and the same resident buys one after waiting half a second.
The regional market retains nine items and one sale. The next step does not
pay or sell again. JSON reports simulated time, positions, household wallets
and needs, Central stock/cash/sales, farm stock, regional wages and treasury,
plus the last command's served stable IDs and wait time.

A command advances 1–64 steps. Each simulates half a second at the
default speed, scaled by a saved playback speed for a supported historical
import. `status` only reads; it reports the rate and pause flag.
`split` advances a copy without changing its source, and neither `split`
nor `init` replaces an existing destination. Use a single writer per
checkpoint and use trusted local storage with hard-link support.

To exercise the shared travel and freight network, try
`"$cli" road central-town-before.sim 1 10 close` or the corresponding
`open` command, ideally in a distinct new fixture before midnight. The
closed road blocks that period's freight but not wage settlement.
Reopening restores the next available freight route; it does not undo a
posted period or teleport a resident.

These files are not interchangeable with the offline fiscal-only CLI, the
ordinary, paid or worker town, or the navigation console. This scenario has
two residents and a single Central site, without an alternate market,
receipt journal, external imports, new work accrual or whole-world support.

## Continue a supported historical Central seed

First import a version-3 save through the bounded importer. Use the
unmodified v0.4.126 Central layout only, and use the exact population
reported by that successful import (4 is just the example below):

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bins
python3 scripts/import-legacy-economy.py legacy-save.json \
  --engine target/debug/simumonde-legacy-economy-import \
  --seed-regional-town imported-central.sim --known-layout v0.4.126-central \
  --fresh-local-counters
target/debug/simumonde-regional-town --legacy-central 4 status imported-central.sim
target/debug/simumonde-regional-town --legacy-central 4 split imported-central.sim continued-central.sim 2
target/debug/simumonde-regional-town --legacy-central 4 advance continued-central.sim 1
```

The prefix selects the known Central receiving layout and population
dimension; it does not fill in missing resident identities or infer a
roster. The actual joined checkpoint decoder verifies dimensions, ordered
resident IDs, roster, roads and matching layout before a command runs.
Keep the prefix for each open. Omitting it selects the smaller synthetic
demo layout. `init` remains synthetic-only; the imported layout is created
by the importer. Choose an unused destination for `split`.

For imported towns, JSON includes the total population, a sample of the
first 16 stable IDs with their corresponding positions, wallets and hunger,
and an overall count of residents served by the last command (the served-ID
list is capped at 64 entries). Clock, treasury, sales and stock still apply
to the whole imported slice. The supported scope is unchanged: no
alternate market, mods, historical queue translation, arbitrary layout or
legacy write-back.
