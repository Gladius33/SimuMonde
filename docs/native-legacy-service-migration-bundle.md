# Optional Linux legacy game queue migration kit

This kit migrates only the waiting queue of a fictional legacy gameplay service. It does not import World state, clinical data, market queues, economic rules or receipts. It contains the standalone Rust queue runner and six neutral Python/Node reader, audit, export and handoff scripts. No archived code or private save is included. This is a local package, not an external release.

Build the standalone runner with the project's pinned toolchain:

```sh
cargo build --locked --release -p simumonde-agents --no-default-features \
  --features legacy-service-queue --bin simumonde-legacy-service-queue
```

On native Linux x86-64 or AArch64, supply the independently obtained expected executable SHA-256 and actual Rust target to both the packager and verifier:

```sh
python3 scripts/package-native-legacy-service-migration.py \
  --native-bin target/release/simumonde-legacy-service-queue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET" \
  --output-dir ./migration-dist
python3 scripts/verify-native-legacy-service-migration-bundle.py \
  --native-bin target/release/simumonde-legacy-service-queue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET"
```

The verifier builds twice, compares tar and sidecar bytes, and then tests the exact extracted allowlist with a small synthetic frozen pair. It needs Python and an already installed Node.js (24 for historical wire compatibility) on host PATH; it never downloads anything. ELF architecture is checked and the runner is executed locally in qualification. The supplied compiler target label is not inferred solely from the ELF header.

Use a separately trusted archive hash before extracting any received kit. The archive's own checksum sidecar does not establish trust. From a verified extraction, obtain trusted capture pins through a separately verified audit of the frozen pair, then run:

```sh
python3 scripts/migrate-pinned-legacy-game-queue.py frozen.json fresh.bin \
  --legacy-journal frozen.json.journal --capture-pins private-capture-pins.json \
  --native-bin bin/simumonde-legacy-service-queue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256"
```

Keep the original base, journal and private pins unchanged in a private local directory, with historical writers stopped. The handoff verifies the frozen source, supplies a counted V2 projection to the exact pinned executable, verifies its readback, and publishes only to a new path. Pins are equality checks, not signatures or provenance. Nothing here repairs a historical journal or promises recovery after power loss.
