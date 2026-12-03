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
