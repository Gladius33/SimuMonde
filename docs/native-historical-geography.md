# Historical base and eastern navigation layouts

`simumonde_agents::mobility::geography::HistoricalLayout` can construct a
navigation-only world with the observed v0.4.126 geography. Use `Base` for the
original six destinations or `EastMarket` to append the separate eastern
market, without moving or changing any original destination. The park is in
the place catalogue but does not consume an occupancy slot. Resolve an
admission slot with `admission_index("market")` or
`admission_index("market-east")` before applying capacity changes. A
navigation checkpoint must be reopened with the same layout.

```rust
use simumonde_agents::mobility::geography::HistoricalLayout;

let layout = HistoricalLayout::EastMarket;
let mut world = layout.create_world(200, 1)?;
let east = layout.admission_index("market-east").expect("east layout");
world.set_building_limit(east, 0)?;
world.reset_building_limit(east)?;
```

The small fixtures record measured values from the verified v0.4.126 archive:

- `fixtures/historical-place-geography-v0.4.126.tsv`: the actual historical
  `World.placeCatalogue()` before and after the eastern account is opened.
- `fixtures/historical-east-admission-v0.4.126.tsv`: a resident attempts to
  cross the eastern market boundary while closed, remains outside after
  save/restore, then enters on reopening. The Central market remains open
  with the same resident and capacity throughout.

The native tests use the published factory, the regular navigation step and
the real on-disk checkpoint. They reproduce both catalogues and the four
movement/admission observations, and reject restoring an eastern checkpoint
into a base-layout world without changing it. This covers the geography and
admission portion of historical cases 147, 167 and 169. It does not create
market accounts, choose economic destinations, serve purchases, or claim
independent throughput or complete territorial logistics.

## Dispatch an actual trip on the currently open roads

`layout.dispatch_to_place(&mut world, resident_id, place_id)` validates the
world's configured geometry, resolves a stable resident ID, and installs the
normal planned trip to the named place's center on the current road graph.
Only places present in the selected historical layout are allowed. A closed
building or unreachable destination is rejected without changing the prior
route or its admission queue. A full but open building may still be targeted;
normal movement and admission determine when a resident can enter.

The archived fixture `fixtures/historical-place-dispatch-v0.4.126.tsv`
records the real Central and East routes from northern node 10, the East
detour when edge 1–2 closes, isolation until edge 1–10 reopens, and the first
movement step after reopening. The native test checks the same waypoints
and position through save and recovery, failed dispatches with unchanged
native checkpoint bytes, and exact continuation versus an uninterrupted
world. The operation provides the route for a caller coordinating movement
or logistics. It does not transfer goods or reproduce inventory, wholesale
settlement, autonomous market choice, or the whole historical World.

### Dispatch separate Central and East trips together

`layout.dispatch_batch(&mut world, &requests)` installs up to 256 distinct
residents' routes at the same clock boundary. It reads a single road and
building state, stages all requests, and returns the routes in input order.
A duplicate resident, bad place, closed destination, or unreachable trip
rejects the whole batch. In particular, a late failure does not consume an
earlier resident's existing admission wait. A successful dispatch cancels the
old request through the regular goal installation and movement paths.

The numeric fixture `fixtures/historical-simultaneous-dispatch-v0.4.126.tsv`
records two actual trips to Central and East in the archived World before
and after closing edge 2–3, then their motion before and after restoring the
archive's saved state. Native batch dispatch reproduces both waypoints and
movements, and the resumed native checkpoint bytes equal an uninterrupted
run. The original archive makes ordinary per-resident decisions; atomic
batch publication is a native capability and not a historical wire claim.
