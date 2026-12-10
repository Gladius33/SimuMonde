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

### Native browser acceptance: road closure and reopening

With the navigation binaries built, run the sandboxed Chromium check (using
the directory that contains both native executables):

```sh
python3 scripts/verify-native-road-browser.py --bin-dir target/debug --browser /path/to/chrome-headless-shell
```

The check starts the local server with the opt-in `--road-acceptance-page` flag,
which enables the two exact test page URLs `/road-acceptance` and
`/road-acceptance?reopen`. A temporary demo checkpoint is used; do not point
the test page at a session you intend to keep unmodified. The page uses the
actual native same-origin road endpoints and checks closure and route in its
DOM. It closes the historical edge 1–2 and observes the detour 1–6–7–2, then
starts a fresh server and browser, sees the retained closure, reopens the
edge, and confirms that replaying the old closure receipt does not reclose
it. This covers the remote road transition in a native acceptance fixture,
not migration of the historical renderer or the full historical browser suite.

### Selecting the initial population

Create a fresh checkpoint for a different population and pass the same
population on every open:

```sh
simumonde-mobility session-init navigation-250.bin --population 250
simumonde-navigation-http navigation-250.bin 8080 --population 250
```

All mobility `session-*` commands accept trailing `--population N`. The
native navigation release bound is 1–1024 agents, and omitting the option
retains the original 4-agent demo. The actual frame contains IDs 1 through
N, retained across restart. Use a separate new file to initialize 1000
agents. Initialization never replaces an existing checkpoint, and a
mismatched population cannot reopen a checkpoint or start serving it.
This is start-time selection, not live resizing or a browser setup form.

Verify the 250- and 1000-agent startup options in sandboxed Chromium:

```sh
python3 scripts/verify-native-population-browser.py --bin-dir target/debug --browser /path/to/chrome-headless-shell
```

The test opts in to a read-only `/population-acceptance` fixture that decodes
the actual native `/frame` response, verifies every ID, and displays the
population, ID range and tick. Each temporary world is advanced once offline
and displayed again after restarting the server and browser. This is a
regression fixture, not a population setup form or a live resize feature.

### Inspecting agents by page

Use `GET /agents/<first-id>/<limit>` in a browser pointed at the exact
announced loopback address, or in a local HTTP client. For example,
`/agents/1/32` returns the first 32 stable agent IDs, coordinates and
movement flags as JSON, plus the total population and authoritative tick.
Follow `next_id` for the next page, or stop when it is `null`.
The first ID must exist, and the maximum page size is 64. No test-page flag
is needed. Inspecting pages does not advance or write the checkpoint. Each
page is a separate read; compare `world_tick` values before treating
different pages as a single snapshot.

### Changing the navigation rate

Stop the single-writer server before editing the same checkpoint from the CLI.
For a session using the default population:

```sh
simumonde-mobility session-speed navigation.bin example-speed-key-01 8
simumonde-mobility session-status navigation.bin
```

The navigation CLI uses the historical selector's ×1, ×2, ×4 and ×8
rates. A change commits no world ticks and keeps any real-input scheduler
debt. On subsequent steps, including steps drawn from that debt, the active
rate scales simulated seconds and feeds the same movement rules, including
the near-observer travel cap. It does not change the fixed 100 ms input step
or scheduler limits. The selected rate survives restart and road
edits. Replaying a prior receipt returns its old result, not a second speed
change or advance. Existing normal-rate state files and advance receipts
remain readable. This is native navigation/clock behavior, not a claim of
historical browser selector or whole-world parity.

The running navigation server also supports `GET /speed` (current speed,
world tick and simulated time) and `POST /speed` with media type
`application/vnd.simumonde.speed-command` and body `<receipt-key> <0.25|0.5|1|2|4|8>`.
An exact replay returns the original rate, and reusing a key for a different
rate returns HTTP 409. This API does not require an acceptance mode.

To check the ×8 remote control path with sandboxed Chromium:

```sh
python3 scripts/verify-native-speed-browser.py --bin-dir target/debug --browser /path/to/chrome-headless-shell
```

The check uses a temporary session and the opt-in `--speed-acceptance-page`
mode to load a scripted fixture. It reads the native simulated time and
agent position, sends a speed and advance command, and then restarts the
server and browser and verifies both receipts without advancing again.
Only that mode recognizes the exact same-origin header for browser calls
to `POST /advance`; unrelated origins remain rejected. The fixture
intentionally changes the temporary session, not a production UI.

Headless speed commands accept the exact tokens `0.25`, `0.5`, `1`,
`2`, `4` and `8`. The two slow rates are also accepted by the
guarded `/exact-step` and read-only `/exact-step-receipt` endpoints.
Other spellings or rates are not rounded or silently translated.
A properly framed short-command request that declares more than 256
body bytes is rejected with HTTP 413 before the body is read. These
are native loopback routes, not the historical backend's HTTP API.

### Pausing and resuming navigation

`GET /pause` reports the authoritative pause state, speed, tick, simulated
time and scheduler debt. Send `POST /pause` or `POST /resume` with
`application/vnd.simumonde.pause-command` and a single receipt key as the
body. While paused, advance calls return zero ticks and discard their
elapsed input while retaining debt gathered before pausing. The state
survives restart without changing route closures or speed. An old pause or
zero-tick advance receipt never pauses or advances the resumed world.

The scoped historical clock-freeze scenario can be verified in sandboxed
Chromium with `scripts/verify-native-pause-browser.py` (same arguments as the
speed check). It uses the opt-in `--pause-acceptance-page` fixture and a
temporary session. This tests the native navigation clock, not the combined
market owner, whole-world pause, or historical UI parity.

### Local operator console

The native navigation binary can serve a small operator page without test
automation, external assets, or a separate web server. For example:

```sh
simumonde-mobility session-init navigation-250.bin --population 250
simumonde-navigation-http navigation-250.bin 8080 --population 250 --operator-console
```

Open `http://127.0.0.1:8080/console` in a browser on the same machine. Inspect
simulated time and scheduler debt, browse agents in pages, set ×1/2/4/8,
pause or resume, and submit one 100 ms input step at a time. Opening,
refreshing or paging does not write or run the clock. Only explicit controls
submit commands. If a timeout makes a command's result uncertain, use
**Réessayer la commande** in the same page to reuse its receipt key.
The tool is local only, with no background clock, historical map or
whole-world controls.

The test uses Node.js with built-in WebSocket support (Node.js 24 tested) and
sandboxed Chromium to click the actual controls:

```sh
node scripts/verify-native-operator-console.mjs /path/to/chrome-headless-shell target/debug
```

### Descriptive weather

The console and `GET /weather` display `clair`, `nuageux` or `pluie`.
A local client can use `POST /weather` with
`application/vnd.simumonde.weather-command` and body `<receipt-key> <label>`.
The archived remote weather control is descriptive: changing weather does
not move agents or run the clock, and subsequent navigation steps use the
same movement rules. Older navigation checkpoints open as `clair`; the
new weather state survives restart. Replaying a receipt returns its original
weather without overwriting the current setting.

### Visible observation frame

`GET /visible-frame/<limit>` returns the existing binary observation format,
bounded to `1..500` resident records. It observes the currently published
observer and includes only residents within the inclusive 900-unit
Euclidean disc. The cap is applied in stable resident order, not nearest-first
order, and an empty view is a valid frame. Tick, simulated time and the
native movement flags come from the same published state. The body is empty
on the request; this endpoint does not move the observer, step the clock,
write a checkpoint or create a receipt. Existing `/frame` is unchanged.

A private v0.4.126 oracle and the native test share synthetic visibility
cases for axis/diagonal boundaries, stable order, a smaller cap and an
empty view. The HTTP process test additionally verifies unchanged checkpoint
bytes and the same result after a restart. This is equivalent only for
bounded visibility/stable IDs/positions, not the historical JSON,
health/job/activity fields, reset epochs, deltas or interpolation.

```sh
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
  python3 -m unittest discover -s scripts/tests -p test_legacy_renderer_visibility.py
cargo test --locked -p simumonde-agents --features legacy-full \
  --test navigation_visible_frame --test navigation_http
```

### Sparse visible stream

`GET /visible-stream/<limit>` starts with a JSON full packet. Reuse its
view limit and request `GET /visible-stream/<limit>/<epoch>/<revision>`
for a compact delta if that observation is still retained. The response
always carries `api`, `epoch`, `revision`, `tick`, `time_seconds` and
`limit`. Full packets carry `agents`; deltas carry `base_revision`,
stable IDs in `remove`, and entire new or changed rows in `upsert`.
For a delta, verify that epoch, limit and base revision match the
client's current baseline. Remove IDs, insert/replace upsert rows by ID,
and emit remaining rows in increasing ID order. A full packet replaces
the client baseline, including when a delta would be larger than full.

The ring retains only eight successful visible observations per listener
across all clients/limits, each at most 500 entries. Revisions identify
observations, not ticks: moving the published observer changes visibility
without simulation time passing. Unknown, expired, wrong-limit or
previous-lifetime revisions trigger a full resync. Nothing in the ring is
a checkpoint, durable receipt, subscriber session or rewind. Reading never
changes the published simulation or its file. The native JSON and endpoint
are distinct from the old API; the observed archived sparse reconstruction
and bounded history policy, not wire compatibility, are the comparison.

```sh
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
SIMUMONDE_NAVIGATION_HTTP_BIN=target/debug/simumonde-navigation-http \
SIMUMONDE_MOBILITY_BIN=target/debug/simumonde-mobility \
  python3 -m unittest discover -s scripts/tests -p test_native_render_stream.py
```

### Optional read-only browser observer

Start the existing HTTP binary with `--renderer-observer` and open
`/renderer-observer` at its announced loopback address. The same page
is available alongside the ordinary, unchanged `/console` in
`--operator-console` mode. The standalone observer has no state-editing
controls, no file access and no automatic polling. Choose 25, 100, 250 or
500 visible residents, then use **Actualiser** to request a published
observation. Green points indicate native movement. Empty views are valid.

The page checks stable IDs, bounds, monotonic revisions and exact
baseline; it applies an entire valid packet or none. It requests a fresh
full view once after a bad packet and clears the display if recovery fails.
An epoch change after server restart replaces the old view in the same tab.
Reading does not advance the simulation or write the checkpoint. Only
selected visibility and sparse-reconstruction behavior from historical
renderer cases 225, 226 and 229 are represented, not the historical JSON,
other world fields, interpolation or full browser parity.

The Chromium acceptance starts real 250- and 1000-resident native sessions,
compares browser-rendered positions to their binary observations across
same-tick visibility changes, simulated movement and restart, checks
invalid-packet recovery, and verifies that the panel only issues reads:

```sh
node scripts/verify-native-renderer-browser.mjs /path/to/chromium target/debug
```

### Verify an uncertain exact-step receipt after a reload

If a finite manual series loses its last response or receives an invalid
success response, it stops at that request. The console keeps only that
one unresolved step in the current tab's same-origin session storage.
After reloading, use **Vérifier le dernier pas** to check the published
receipt. This action never submits another step or starts the series.
If the receipt is not retained or the published checkpoint cannot be
verified, the console does not infer a result. **Écarter le suivi du reçu**
clears only the local marker; it does not cancel an already applied step.

Native console clients can POST the exact original
`<key> <expected-tick> <rate>` to `/exact-step-receipt` using
`application/vnd.simumonde.exact-step-receipt` and the same-origin
restrictions. It returns the original `ticks` and `world_tick` only if
the current published file matches the owner and the retained key
matches the exact command digest. Unknown or evicted keys return 404,
a key bound to a different payload returns 409, and an unavailable or
replaced checkpoint does not yield old in-memory history. This does not
inspect other command receipts, import old receipts, or recover across
different origins or browser tabs.

The isolated v0.4.126 case 36 verifies a positive historical fiscal
transaction replay across restart and payload conflict. The native
console proves only the corresponding receipt persistence and no-repeat
invariants for a finite navigation step. Chromium tests a malformed
successful response after an actual commit, restarts the server,
reloads the same tab, and obtains the original positive result without
changing the checkpoint. Historical fiscal effects and wire compatibility
are not claimed.

### Optional local agricultural profile preview

Start with `--farm-mod-preview` on a build that has `economy,navigation`
and open `/farm-mod-preview` at the announced loopback address. This
panel is also available on these builds in `--operator-console` mode.
Choose the built-in beekeeping example or one local JSON file up to 4 KiB.
The identified API-1 manifest permits only the known metadata and an
`economy.farm_yield_multiplier` from 0.5 to 2. Invalid input leaves the
current preview selection untouched. No manifest file, text, URL or code
is sent to the server.

Only the validated multiplier is passed to the read-only
`/farm-yield-preview/<factor>` endpoint. The native rule projects
one period for an open, empty Farm at the published session population
and reports the default and selected crop yields before stock pressure.
For 250 residents, the archived beekeeping declaration predicts 3 units
instead of 2; Chromium checks the same native result with the actual
archived manifest. This preview does not apply or persist a mod, alter
jobs, allocate stock, run a live economy or download anything. The
selection is local to the page and resets on reload.

```sh
python3 scripts/verify-native-farm-mod-browser.py \
  --archive /path/to/SimuMonde-v0.4.126.zip \
  --browser /path/to/chromium --bin-dir target/debug
```

### Deltas d'observation sans serveur

Le socle Rust expose `SparseObservation::between` pour comparer deux
trames d'observation valides, `removed` et `upserted` pour relever les
changements et `rebuild` pour reconstituer la trame suivante à partir de
sa source empruntée. Le moteur ne joue aucun pas et n'écrit aucune
sauvegarde. Un même tick peut porter un changement de visibilité. Un
recul d'horloge, des identifiants non ordonnés et des coordonnées non
finies sont refusés. Le transport HTTP utilise ces mêmes règles ; il
continue de gérer lui-même ses révisions et retours en trame complète.
Ce contrat ne désigne pas le monde d'origine et ne prétend pas reproduire
tout le format JSON historique.
