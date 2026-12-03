# Historical browser case map (v0.4.126)

Case IDs below are the one-based ordinals in the historical report arrays:
B = navigateur, A = autoritaire. The known-SHA private reference archive was
rerun in Linux Chromium Headless Shell 158.0.8127.107: B 17/17 and A 7/7.
These are **historical JavaScript pass counts**, not native Rust parity.
This map tracks assertion-level correspondences rather than assigning a
historical case to each similarly named Rust feature.

| Case | Historical observables | Native evidence and limits |
|---|---|---|
| B01 Compact population | 1000 residents, exactly 84500 allocated bytes | [Population browser](../scripts/verify-native-population-browser.py) checks real native populations; JS allocation count not claimed. |
| B02 Speed | ×8 selected, clock advances >3 during an 850 ms interval | [Speed browser](../scripts/verify-native-speed-browser.py) and [console](../scripts/verify-native-operator-console.mjs) check real ×8 and exact finite stepping at the selected rate. No legacy automatic wall-time stepping claim. |
| B03 Pause | Paused, unchanged world time after 450 ms | [Pause browser](../scripts/verify-native-pause-browser.py) checks paused commands/time and durable resume; the [console](../scripts/verify-native-operator-console.mjs) also refuses a finite run while paused, stops even with one pending step, and does not continue after reload. Partial native evidence, not the historical autonomous loop. |
| B04 Civil incident | First displayed event changes to civil incident | The [operator console](../scripts/verify-native-operator-console.mjs) exercises a reversible, neutral maintenance interruption on the actual native demonstration building. It confirms the durable action and reads back admission capacity across restart. Partial only: not the historical incident event or its effects. |
| B05 Treatment | Treatment counter increases, stock decreases by one | Not evaluated by this nonclinical browser work. |
| B06 Delivery | Sales increase, treasury +75, food −10 | [Market browser](../scripts/verify-native-navigation-market-browser.py) exercises other native sales. The opt-in [operator console](../scripts/verify-native-operator-console.mjs) now reads actual posted Central/East stock and sales; neither proves the historical delivery assertion. |
| B07 Beekeeping mod | Fetch manifest, selected mod name changes to expected | [Local profile preview](../scripts/verify-native-farm-mod-browser.py) selects the actual archived manifest locally, shows its name, and obtains the same bounded 2→3 crop projection from the native rule. No historical URL loading or active World mod. |
| B08 Transaction journal | Positive ledger sequence and delivery journal entry | The opt-in [operator console](../scripts/verify-native-operator-console.mjs) displays real published per-market ledger sequence counters. It does not expose a transaction journal or demonstrate the historical delivery entry. |
| B09 Compact routes | Routes built, same 84500-byte budget | [Navigation browser](../scripts/verify-native-navigation-browser.py) exercises real routes and movement; native representation/metrics differ. |
| B10 Weather | Rain then clear in the browser snapshot | [Console](../scripts/verify-native-operator-console.mjs) observes real rain then clear and checks persisted rain; native DOM and session replace the historical snapshot hook. |
| B11 Local save | Browser localStorage JSON v3, population and two exact array lengths | [Console](../scripts/verify-native-operator-console.mjs) downloads the byte-exact current native checkpoint and reopens the downloaded copy. Partial native evidence only: neither legacy JSON v3 nor localStorage is emulated. |
| B12 Exact restore | Restore time, treasury, stock and mod after a change | [Console](../scripts/verify-native-operator-console.mjs) verifies a selected native file and, on a separate explicit action, opens its exact navigation state and receipts in an isolated console while leaving the active session untouched. Partial native evidence, no treasury, stock, mod, or historical full World reload. |
| B13 Invalid mod | Error UI, unchanged active mod | [Local profile preview](../scripts/verify-native-farm-mod-browser.py) rejects an invalid local version and leaves the selected name/prediction intact without making any native request. Partial: selection is an isolated preview, not active World state. |
| B14 Map | Zoom in/back within tolerance, canvas click shows inspection | [Console](../scripts/verify-native-operator-console.mjs) tests reversible SVG zoom and clicking a real road node to read coordinates and neighbors. It covers the road map, not the historical canvas or whole-town inspection. |
| B15 Variable population | Live browser resets to 250 then 1000 | [Operator console](../scripts/verify-native-operator-console.mjs) explicitly starts separate native 250- and 1000-agent sessions, verifies both live browser totals and advances both without resetting the original. Partial evidence, not the historical same-session reset. |
| B16 Keyboard | Resume, hold D, player X increases >5 | [Console](../scripts/verify-native-operator-console.mjs) holds D and observes durable authoritative X motion independent of the simulated clock. Native observer controls LOD but is not the historical continuously moved player/camera. |
| B17 Timing statistics | Samples >0, finite P95 and P99 | [Console](../scripts/verify-native-operator-console.mjs) verifies finite P95/P99 from actual committed engine ticks. Native timing is the mobility step only, not the historical sampling pipeline or entire browser runtime. |
| A01 Initialisation | Population 100 and visible canvas | Native HTML console differs; no equivalent canvas assertion. |
| A02 Remote pause | Both iframe snapshot and server paused | [Pause browser](../scripts/verify-native-pause-browser.py) checks native authority via browser; historical iframe mirror protocol not claimed. |
| A03 Remote weather | Both iframe snapshot and server rain | [Console](../scripts/verify-native-operator-console.mjs) reads native authority into DOM and observes rain after restart; historical iframe protocol not claimed. |
| A04 Remote delivery | Client ledger sequence grows, server treasury +75 | No matching native delivery assertion. |
| A05 Server save | Acknowledgement of explicit save control | [Console](../scripts/verify-native-operator-console.mjs) now clicks a real Save control and shows acknowledgement only after native atomic publication. It reopens that same file without changing clock or state; the saved representation is the bounded native navigation slice, not the historical complete server save. |
| A06 Remote population | Client and server both reach 120 after reset | Browser and loopback server agree on live populations of newly created isolated sessions. Different count presets and no remote destructive reset: still partial. |
| A07 Remote road edit | Close edge 1–2 and reopen; both browser and server show canonical closed edge then an empty set | [Road fixture](../scripts/verify-native-road-browser.py) and [operator console](../scripts/verify-native-operator-console.mjs) now verify this observable with native edge pairs instead of packed JS edge keys. Also verifies deterministic detour, restart and invalid non-edge rollback. |

## Native operator road controls

Open the native navigation operator console and select two node IDs under
**Réseau routier**. **Calculer le trajet** is read-only. **Fermer le segment**
and **Rouvrir le segment** are durable commands for adjacent nodes. A
non-adjacent pair can still be inspected as a route; edits are rejected by
the server. The closed-edge list comes from the live service, not a local
browser toggle. Edits do not advance the clock.

With the navigation binaries built, run the actual-page check using local
Chromium and Node:

```sh
node scripts/verify-native-operator-console.mjs /path/to/chromium target/debug
```

The check clicks the controls, observes 1→2 becoming 1→6→7→2 and reads the
same authoritative closed-edge change independently. It restarts the server
and tests read-only inspection 1→6→7 and non-edge rejection before reopening
1–2. The resulting route is again 1→2 with no closed edges. This checks only
the stated browser behavior, not the legacy renderer or every browser case.

## Native engine timing

The console reports nearest-rank P95/P99 over at most the last 128 committed
navigation steps in the current native process. The monotonic wall-time sample
covers only the actual mobility step, including its movement and indexes.
It excludes command transport, scheduling preparation, checkpoint decoding and
writing, browser work, and network latency. This is not a CPU-percent or a
whole-world benchmark. Small sample counts are shown explicitly. Paused and
replayed commands do not produce samples. On native process restart the timing
window is empty and the simulation state is unchanged.

## Road map inspection

The navigation console reads the actual 14-node/15-edge topology from the
native road graph endpoint and combines it with authoritative route and
closure readback. The diagram highlights the active inspected route and
draws closed segments dashed. Click a road node, or focus it and press
Enter or Space, to inspect its coordinates and connected nodes. Zoom is
bounded and reversible; neither zoom nor node inspection edits the world,
advances time or changes the checkpoint. The map depicts the road graph;
it does not reproduce the historical full-town canvas or entity inspection.

## Keyboard observer

Focus the « Déplacer l’observateur » area in the local operator console and
hold an arrow or ZQSD/WASD. The keyboard submits one bounded 32-unit cardinal
step at a time; it does not dispatch the next step while a command is pending.
Releasing the key or leaving focus stops the repeat. A command in flight can
finish after release. The marker and coordinates come from the authoritative
observer, which determines the next simulation tick’s distance-based LOD.
Movement is possible while the clock is paused and never consumes clock time
or changes agents directly. The position survives server restart; repeating a
receipt key cannot move it again. The operator-console flag and exact browser
origin are required for writes. This is not a continuous camera or a player
entity and does not reproduce the historical velocity formula.

## Explicit save

**Enregistrer le point de reprise** asks the local operator service to write its
current native checkpoint and the new save receipt as one atomic publication.
The server uses only the checkpoint selected at startup; the browser sends no
path, receives no server path, and does not download the file. The acknowledged
tick is the one written, with the simulation state unmodified. Retrying the
same receipt after an uncertain response cannot produce a second write. This
sits alongside the existing automatic persistence of commands. It is not
historical browser localStorage, a whole-world save or a power-loss guarantee.

## Download the published native point of recovery

The operator console's **Télécharger le point de reprise** button uses a
read-only export of the current committed navigation session. It receives
only the exact native V2 checkpoint bytes already published by the server.
The server reads the one startup-bound file with bounded V2 framing,
checksum, and receipt validation, and compares both model and receipt
window to the live owner before returning it. Missing, damaged, stale or
otherwise non-matching sources are not downloaded or repaired. The export
creates no receipt, does not step the simulation, and does not restore a
file. Only the browser writes the download with the fixed name
`simumonde-navigation.bin`.

The endpoint is available only in the explicitly enabled loopback console,
requires the exact local origin and a fixed media/body request, and accepts
no file path. The file is not encrypted or authenticated, and contains
the native bounded receipt window along with the simulation state. Keep it
private and reopen it with the same native population/layout, one writer
per checkpoint. This is not a legacy browser import, a localStorage
replacement, or a full-world save.

The Chromium acceptance clicks the real control, compares the downloaded
bytes with the published commit, starts a separate native process from the
actual download, and checks its clock, roads and observer. The HTTP
acceptance also replays an original receipt without changing the copy,
advances the copy independently, and exercises foreign-origin,
missing/damaged and stale-file rejections.

## Verify a browser-selected native checkpoint without restoring

Choose a native `.bin` file and click **Vérifier sans restaurer**. Merely
selecting the file transmits nothing. The explicit check sends only its bytes
(up to 512 Kio) to the same loopback console, not its name or path. The
server reads the bounded body under its request deadline and writes no file.
It verifies the V2 envelope, checksum, typed native state and recorded
seed/population/layout against the running owner. It validates the receipt
window's known request/reply shapes and tick bounds without re-executing
commands or exposing receipt contents.

The result displays the candidate's clock and native controls and says
whether the model **and** receipts match the live session, or whether the
candidate is structurally compatible but different. This is diagnostic only:
it is not authentication, authorization to replace the live state, a
whole-world import, or a claim that the historical browser load is ported.
The browser reports an invalid envelope, incompatible configuration/state,
or invalid typed receipts without restoring anything.

Chromium exercises real file selection for exact, older same-model receipts,
corrupt and alien files. The native HTTP tests additionally use a
same-population/seed different physical layout and a CRC-valid future receipt,
reject foreign origin and excessive lengths, and verify unchanged live
checkpoint bytes and frame.

## Launch an isolated native simulation from the console

Start the existing session with the explicit opt-in flag:

```sh
simumonde-navigation-http authority.bin 0 --population 250 --operator-console --allow-new-sessions
```

The console offers **Créer une session de 250 agents** and
**Créer une session de 1 000 agents**. Each successful request displays a
link to a separate live loopback console, independently owning a fresh native
navigation state and receipt window. The active clock and checkpoint are not
reset or copied. The selected count must be exactly one of the two presets,
and the same native count should be used to reopen its checkpoint later.

The preset controls can create at most two fixed sibling files in the
original checkpoint's directory, `simumonde-new-250.bin` and
`simumonde-new-1000.bin`, with no-clobber publication. The browser never
chooses a path. An existing file is neither overwritten nor automatically
opened, even after restarting the parent. During the current process a
repeat action returns the already-running console for that preset instead
of creating another file or listener. Children cannot create descendants.
The two consoles stop when the parent server process exits; their files
remain available to open explicitly as independent sessions. Treat the
directory as private and do not run concurrent writers for a checkpoint.

Chromium verifies both new live population counters, independently advances
both native sessions, and goes back to the original unchanged epoch and
configuration. Native HTTP tests cover invalid/foreign requests, preexisting
slots, idempotent retries, isolation and process exit. This is native
population selection with a safe new-session workflow, not localStorage,
the historical 120-agent remote reset or whole-world reload.

### Open a verified candidate in its own console

With the same explicit `--allow-new-sessions` opt-in, select a native
checkpoint, use **Vérifier sans restaurer**, then click **Ouvrir cette
sauvegarde dans une copie séparée**. The second explicitly requested local
operation repeats the bounded same-origin validation, including configuration,
typed state and receipts. It publishes the selected checked bytes unchanged
to the fixed sibling file `simumonde-restored-session.bin`, then starts one
separate loopback console in the parent server process. The original owner
is never reset, overwritten or switched; the checked candidate is untouched.
The new owner may independently advance and update only its copy.

One restored copy is allowed per parent process, in addition to the fresh
population presets. Repeating the exact selected bytes returns the same
running copy, not a rewind; other candidates and preexisting destination
files are refused without overwrite. The restored console cannot create
descendants and stops when the parent process exits. Its file remains for
an explicit native reopen. No request names a destination or authenticates
a file's provenance.

Chromium checks a real selected paused candidate at tick 2, its weather
and road closure in the separate copy, and the original tick-1 checkpoint
staying byte-identical. Native tests also verify old receipt replay in the
copied owner and rejection of missing opt-in, foreign origin, damaged bytes
and a preexisting destination. This proves native navigation restoration in
a separate owner, not the historical browser load of the complete World.

## Observe a published paired-market file without changing either owner

This optional observation uses the existing paired-market file reader from a
build explicitly enabling `economy,navigation,behavior,social` without
default features. A navigation-only build rejects the option and retains
its original dependency profile. Start the server against a private local
directory and give it the exact paired checkpoint path at startup:

```sh
simumonde-navigation-http authority.bin 0 --population 250 --operator-console   --observe-paired-market paired.state
```

The optional `--allow-new-sessions` flag may precede the observation option.
A separate child console never inherits observation access. The browser
must click **Lire le dernier état publié**; it cannot select a path or
initiate an economic action. The one same-origin loopback request reads
the published paired file through its existing bounded typed reader. The
reply contains only the recorded period and observation time plus each
market's open flag, stock, completed sales and ledger sequence as exact
decimal text. It contains no wallets, individual records, paths or
receipts and executes no external processes.

The result is the latest **successfully read publication** of a separate
economic owner, not a time-synchronized or continually refreshed
navigation state. Recheck explicitly to see another publication. A missing,
invalid or wrong-type source is reported unavailable, and the previous
figures are hidden rather than reused. No file is repaired or written.
The browser's paired acceptance uses the real synthetic market demo,
confirms both stock/sale rows and ledger counters, rejects a corrupt
publication, and leaves both the navigation and market files unchanged.
This is partial B06/B08 observability, not delivery, journal publication
or historical full-world parity.

## Neutral maintenance on the fixed demonstration building

The local operator console can temporarily close **its own fixed navigation
admission building** for maintenance, and later restore its exact prior
positive admission limit. The current native label is an administrative
maintenance confirmation, not the historical World incident event. The
request uses the existing receipt-bearing command authority with exact
local Origin, a fixed action and no place index, path or caller-supplied
capacity. The same saved record owns the active indicator, restoration limit,
admission state and receipt. There is no wall-clock toggle or automatic reopen.

Closure uses the real admission gate: new entry is closed, occupants can
leave, and old waiting requests cancelled by the gate are not restored.
The operation reverses the capacity policy only. It does not reopen a site
already closed by another policy. Replaying a prior successful receipt after
reopening cannot close the building again. Testing covers an existing
non-default limit, an external zero-capacity policy, and a failed checkpoint
publication that leaves the active state untouched.

Chromium clicks the actual maintenance button at native tick 1, confirms
capacity 0 after restart, then restores capacity 3 without advancing the
clock. The checkpoint preview also recognizes these typed maintenance
receipts. This is bounded B04 admission evidence; it does not model injury,
treatment, security incidents or whole historical World parity.

## Execute a fixed number of native steps, then stop

The local console can run a manually selected series of 5, 10 or 20 native
steps. Nothing runs when the page loads. The same receipt-bearing scheduler
processes each request serially. The exact-step command binds the caller's
observed tick and speed before publishing, refuses an already changed,
paused or debt-bearing owner, and commits exactly one native step. Retry of
the identical committed receipt returns its recorded reply without adding
a step. The ordinary elapsed-time command is unchanged.

**Arrêter après le pas en cours** sends no new steps. It confirms the stop
only after any already sent step settles. The browser does not try to undo an
accepted command, generates no automatic retries, and retains an uncertain
request only for the existing explicit retry action. The next step is never
sent after an error. Hiding or leaving the page stops the series; reloading
does not resume it. A single already accepted request may survive the unload.
The short pacing delay is only an opportunity to stop and is not simulated
elapsed time, catch-up debt, or continuous wall-time playback.

The Chromium test measures exactly five ×8 steps, confirms pause blocks
start, stops midway, holds a real request in flight before stopping, and
rechecks that neither stop nor reload leaves another running step. The
native HTTP test also distinguishes clock/rate mismatch and existing debt,
and verifies durable receipt replay after server restart.
