# Optional Linux neutral admission migration kit

This kit projects a **single rectangular venue** and its FIFO from a SHA-pinned frozen historical v3 base. The legacy names `market` and `clinic` select known built-in geometry only. It does not import markets, healthcare, general gameplay state, or an entire World. It needs no archived source, Node, or journal decoder, and will not replay a journal, repair compaction, or transfer retained receipts.

Build the standalone runner using the project's pinned toolchain:

```sh
cargo build --locked --release -p simumonde-agents --no-default-features \
  --features navigation --bin simumonde-admission-venue
```

On native Linux x86-64 or AArch64, supply the independently obtained expected executable SHA-256 and actual Rust target:

```sh
python3 scripts/package-native-neutral-admission-migration.py \
  --native-bin target/release/simumonde-admission-venue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET" \
  --output-dir ./migration-dist
python3 scripts/verify-native-neutral-admission-migration-bundle.py \
  --native-bin target/release/simumonde-admission-venue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET"
```

The verifier builds twice, compares tar and sidecar bytes, and then qualifies the exact extracted allowlist with a synthetic frozen save and a real native checkpoint. It invokes the extracted tools with an empty PATH. It needs installed Python and the native Linux executable, not Node or downloads. The ELF header checks architecture; the supplied target's compiler ABI label is not independently inferred.

Obtain the archive hash through a separately trusted channel before extracting a received kit. Its checksum sidecar does not establish trust. From a verified extraction, stop historical writers and keep the original save in a private local directory. Supply its independently obtained SHA-256, explicitly select the layout and place, and set a new checkpoint path:

```sh
python3 scripts/migrate-pinned-legacy-neutral-admission.py frozen.json fresh.bin \
  --source-sha256 "$TRUSTED_SOURCE_SHA256" --known-layout v0.4.126-base --place market \
  --native-bin bin/simumonde-admission-venue --native-sha256 "$TRUSTED_NATIVE_SHA256"
```

The handoff seeds and reads back the staged checkpoint using the exact pinned executable. A wrong pin, mixed venue state or an existing destination is refused. Pins are equality checks, not signatures or provenance. The source is not modified; this is a local package and not a public release or a power-loss guarantee.
