# SimuMonde native operator bundle (pre-V1, Linux)

This bundle runs the native navigation operator console locally and includes
the separate offline household-town, regional fiscal and joined Central CLIs. It is not
the complete historical SimuMonde world, a hosted site, or a V1 release.
It needs compatible Linux executables, Bash, IPv4 loopback, and a local
filesystem that supports hard links for no-clobber checkpoint creation.

## Launch after extraction

Verify the archive before extraction, then check every bundled file:

```sh
sha256sum -c simumonde-native-operator-x86_64-unknown-linux-gnu.tar.sha256
mkdir operator && tar -xf simumonde-native-operator-x86_64-unknown-linux-gnu.tar -C operator
cd operator
sha256sum -c SHA256SUMS
./launch-operator "$HOME/navigation-demo.bin" --population 250 --port 8080
```

Open `http://127.0.0.1:8080/console` on this machine. Browse agent pages,
inspect simulation time, set speed or weather, pause or resume, and advance
the clock explicitly. Road closures/reopenings are available via the
receipt-backed native road API. For example, with the server running:

```sh
curl -fsS http://127.0.0.1:8080/route/1/2
curl -fsS -H 'Content-Type: application/vnd.simumonde.road-command' \
  --data 'operator-road-1-2-close 1 2 close' http://127.0.0.1:8080/road
curl -fsS http://127.0.0.1:8080/route/1/2
```

Population is required and bounded to 1–1024. The launcher creates a new
checkpoint only when absent and never replaces an existing one. To restart,
stop the first process and repeat the same command with the same population.
A mismatch or unreadable checkpoint is an error, not a reset. Use a distinct
new path for a different population and never run two writers against the
same checkpoint. Omit `--port` (or use 0) to get an available loopback port;
the actual `127.0.0.1:<port>` is printed on stdout.

A separate composed navigation-and-market demonstration can be read with
`bin/simumonde-navigation-market session-status <market-session-file>`.
For a new demonstration use `session-init` on its own new file first.
That file is independent of the operator navigation session.

## Run the household town offline

Run these commands from the extracted bundle. Choose a **different file**
from the navigation console and the separate payroll demonstration:

```sh
bin/simumonde-town init "$HOME/household-town-demo.bin"
bin/simumonde-town capacity "$HOME/household-town-demo.bin" workplace=close central-market=close
bin/simumonde-town advance "$HOME/household-town-demo.bin" 10
bin/simumonde-town status "$HOME/household-town-demo.bin"
bin/simumonde-town capacity "$HOME/household-town-demo.bin" workplace=reset central-market=open
```

This needs no running server, browser or network. Closing the workplace
and central market releases the worker and cancels the existing central
waiter; over 10 steps the worker reaches the east market. The durable
file is reopened on each command and is not interchangeable with the
browser console checkpoint. Keep one writer per town file. See the bundled
`TOWN.md` for the two-resident scenario, JSON outputs and limits.
No command-receipt journal or automatic clock is provided by this town CLI.

## Replay-safe paid town and regional fiscal scenarios

The paid town has a paid source and an optional distinct receipt session.
Neither is the ordinary household-town or navigation-console checkpoint:

```sh
bin/simumonde-town paid-init paid-source.bin
bin/simumonde-town paid-capacity paid-source.bin workplace=close central-market=close
bin/simumonde-town paid-receipt-init paid-session.bin paid-source.bin
bin/simumonde-town paid-receipt-advance paid-session.bin bundle-town-key-0001 1
bin/simumonde-town paid-receipt-advance paid-session.bin bundle-town-key-0002 9
bin/simumonde-town paid-receipt-advance paid-session.bin bundle-town-key-0001 1
bin/simumonde-town paid-receipt-status paid-session.bin
```

The old key returns its original result while the live session retains
the later east-market purchase. A separate bounded regional scenario
shows public funding and wages at the simulated midnight boundary:

```sh
bin/simumonde-regional-fiscal init regional-before.bin
bin/simumonde-regional-fiscal advance regional-before.bin 86399
bin/simumonde-regional-fiscal split regional-before.bin regional-midnight.bin 86400
bin/simumonde-regional-fiscal status regional-midnight.bin
bin/simumonde-regional-fiscal advance regional-midnight.bin 86400
```

The split leaves the pre-boundary source unchanged; repeating second 86400
does not pay again. Use fresh filenames for initialization and split, and
keep the regional checkpoints separate from all town, console and separate
market files. The offline programs do not feed one another or run the
whole historical world. See `TOWN.md` and `REGIONAL-FISCAL.md` for scope
and limits.

## Joined Central town and version-3 importer

The separate joined Central town combines real household arrival and FIFO
checkout with regional wages and restock. Use its own new checkpoint:

```sh
bin/simumonde-regional-town init joined-before.bin
bin/simumonde-regional-town advance joined-before.bin 1
bin/simumonde-regional-town split joined-before.bin joined-midnight.bin 1
bin/simumonde-regional-town status joined-midnight.bin
```

The packaged importer needs Python 3 (standard library only). Try its
read-only economic projection on the included public observation sample:

```sh
python3 import-legacy-economy.py samples/legacy-economy-v3-observation.json   --engine bin/simumonde-legacy-economy-import
```

That sample is an economic projection, not a complete save. With your own
supported unmodified v0.4.126 version-3 Central save, you can import and
continue the joined slice. Use the actual population reported by the
importer, 4 in this example:

```sh
python3 import-legacy-economy.py legacy-save.json   --engine bin/simumonde-legacy-economy-import --seed-regional-town imported-central.bin   --known-layout v0.4.126-central --fresh-local-counters
bin/simumonde-regional-town --legacy-central 4 status imported-central.bin
bin/simumonde-regional-town --legacy-central 4 split imported-central.bin continued-central.bin 2
```

No repository checkout, Git, Rust or other dependencies are needed for
these extracted commands beyond the bundle's Linux runtime, Bash for the
console launcher, and Python for importing. Private historical saves,
source and mods are not bundled. The importer does not support arbitrary
layouts or whole-world conversion. Use distinct checkpoint paths for the
joined native demo, imported continuation, fiscal-only owner, ordinary
town, paid town/receipt session, and navigation console. See
`REGIONAL-TOWN.md` for current boundaries.

## Build locally

```sh
cargo build --locked --release -p simumonde-agents --features legacy-full --bins
python3 scripts/package-native-operator.py --bin-dir target/release   --output-dir dist-operator --target x86_64-unknown-linux-gnu
```

Use the actual Linux target label. Identical built executables and companion
files create byte-identical USTAR archives and SHA-256 files in independent
output directories. The packager will not replace an existing archive or
checksum. This does not claim reproducible Rust builds across environments
or support for non-Linux launchers.

With Python 3.12 or newer, repeat the extracted-bundle acceptance check:

```sh
python3 scripts/verify-native-operator-bundle.py --bin-dir target/release   --target x86_64-unknown-linux-gnu
```

The Linux acceptance also runs the extracted launcher against a separate
temporary checkpoint: it commits and acknowledges one tick, pauses, leaves
another HTTP request body incomplete, and sends SIGTERM to the foreground
process. It checks that the listener closes and the acknowledged checkpoint
is byte-identical. A new process from the same package replays the original
receipt, refuses a changed replay (HTTP 409), and applies the unfinished
request exactly once when explicitly retried after resume. The final bytes
must match a separate uninterrupted run.

This exercises process interruption before a complete request and reopen
after an acknowledged command. It does not simulate power loss, prove
durability if interrupted in the middle of a filesystem write, or qualify
packaging on Windows/macOS.

## Examine a frozen historical file without starting the operator

`python3 inspect-legacy-world-clock.py checkpoint.json` reads the saved
clock metadata in a recognized v1, v2 or v3 World JSON file. It reports
historical defaults when speed or pause is absent and refuses invalid
explicit values and unresolved sidecars. It does not import the World.

The extracted bundle also includes the journal decoder and private pin
comparator. Use `import-legacy-economy.py --audit-legacy-journal` with the
base and exact sibling journal explicitly identified. That operation
requires Node.js to run the bounded data-only decoder. No Node.js is
needed for the standalone clock inspector. Neither path publishes a
checkpoint, authenticates the old files or declares V1 readiness.
