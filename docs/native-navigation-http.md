# Local transactional navigation HTTP demo

Initialize a new demo session, then open it in a loopback-only process:

```text
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-mobility -- session-init demo.session
cargo run --quiet --locked -p simumonde-agents --features navigation --bin simumonde-navigation-http -- demo.session 8250
```

The service prints its `127.0.0.1:port` address; pass `0` for an
ephemeral port. In a separate terminal:

```text
curl --output frame.bin http://127.0.0.1:8250/frame
curl -H "Content-Type: application/vnd.simumonde.navigation-command" --data "navigation-tick-01 650" http://127.0.0.1:8250/advance
```

`GET /frame` returns the documented binary observation frame, including
the real navigation coordinates, tick and stable agent IDs. It is not
the clock-only HTTP JSON status. `POST /advance` accepts a receipt key
and whole elapsed milliseconds in 0..=1000. An exact replay has the same
JSON result as the original request; a retained key with a different
duration returns HTTP 409. Stop the service before reopening it or
using the standalone CLI as a writer for the same file.

The adapter serves only the fixed demo layout, one local request per
connection, with bounded headers, request body, and read time. It
provides no CORS, authentication, TLS, multi-writer protection, browser
renderer, other domain state, legacy API compatibility or power-loss
recovery guarantee. Do not expose it through a proxy or port forward.

Acceptance: `cargo test --locked -p simumonde-agents --features navigation --test navigation_http`.

## Road closure and reopening through the local service

```text
curl http://127.0.0.1:8250/route/1/2
curl -H "Content-Type: application/vnd.simumonde.road-command" --data "navigation-http-road-01 1 2 close" http://127.0.0.1:8250/road
curl http://127.0.0.1:8250/route/1/2
curl -H "Content-Type: application/vnd.simumonde.road-command" --data "navigation-http-road-02 1 2 open" http://127.0.0.1:8250/road
```

The read endpoint returns the current closed edges and deterministic
route. The edge 1–2 fixture changes from direct to 1→6→7→2 and back,
without advancing the simulation clock. The command receipt and closure
persist together. After a restart a matching retained key returns the
original result, including after a later reopening, without applying the
old closure again. The new endpoints require exact loopback Host and,
if present, their exact same HTTP Origin; there is no CORS.

This exercises the native remote state transition from the historical
road closure scenario, not the legacy browser or renderer contract.
