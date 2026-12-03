# Native joined navigation and market HTTP demo

The service runs the receipt-backed **navigation and payroll** slice directly
in Rust, using the same checkpoint as the native combined CLI. It is separate
from the older clock and navigation HTTP binaries:

```text
cargo build --locked -p simumonde-agents --features navigation,economy --bins
target/debug/simumonde-navigation-market session-init demo.receipts
target/debug/simumonde-navigation-market-http demo.receipts 8251
```

On Windows use the `.exe` binaries. The process announces its IPv4 loopback
address; port `0` selects an ephemeral port. In a separate terminal:

```text
curl http://127.0.0.1:8251/status
curl -H "Content-Type: application/vnd.simumonde.navigation-market-command" --data "joined-http-test-01 29100" http://127.0.0.1:8251/advance
```

The status JSON shows position, tick, simulation time, market phase, cash,
and payroll. The request body is a receipt key, target simulation second,
and optionally one closure slot. The next second advances both domains:
at 29,100 the fixture moves the agent and pays seven units. An exact replay
returns the original JSON receipt even after later movement; a changed
input for the same retained key returns HTTP 409.

The service requires its exact literal loopback Host, and if Origin is
present it must match that exact HTTP origin. It has no CORS, authentication,
TLS, browser UI or multi-writer protection. Use one process writing to the
checkpoint at a time; stop the server before standalone CLI writes. This
is one fixed native slice, not a World save, legacy endpoint, V1 release or
a power-loss recovery guarantee. Do not expose it through a proxy or port
forwarding.

Acceptance: `cargo test --locked -p simumonde-agents --features navigation,economy --test navigation_market_http`.

## Direct Chromium acceptance

To run the real browser against the Rust transport with no Python proxy,
build the release binaries and invoke the development harness:

```text
cargo build --locked --release -p simumonde-agents --features navigation,economy --bins
python3 scripts/verify-native-joined-http-browser.py --browser /path/to/chrome-headless-shell --bin-dir target/release
```

The harness opens the native binary with `--acceptance-page`, a temporary
checkpoint, and an ephemeral loopback port. The opt-in serves exactly
`/acceptance` and `/acceptance?replay`; these routes are absent by default.
The embedded page can only fetch its own origin. Chromium keeps its normal
sandbox. The document fetches the real Rust API, displays movement and
payroll, then a fresh browser profile opens the restarted native service
to replay the old receipt. The test checks unchanged DOM values and file
bytes, plus HTTP 409 for conflicting input. The Python harness only starts
local processes and compares results; it serves or forwards no requests.

## Pause and resume the authoritative world

Use the same media type as advancement. These commands take a receipt key
only, and change neither simulation time nor agent or payroll state:

```text
curl -H "Content-Type: application/vnd.simumonde.navigation-market-command" --data "joined-pause-http-01" http://127.0.0.1:8251/pause
curl -H "Content-Type: application/vnd.simumonde.navigation-market-command" --data "joined-resume-http-01" http://127.0.0.1:8251/resume
```

Status includes `paused`. New advance commands attempted during pause
return HTTP 409 without consuming the key. After resuming, they are
retryable. A matching previously successful command still replays its
original result, without moving agents or repeating the switch. Different
operations or modes with the same retained key are conflicts.

Older native receipt files open unpaused; their original receipts remain
readable and the next committed command writes the versioned pause state.
This verifies the narrow authoritative pause behavior under normal process
restart, not historical World parity or unattended wall-clock continuation.
