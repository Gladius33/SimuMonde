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
