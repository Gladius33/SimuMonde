# Independent headless SimuMonde core scenario bundle

This archive contains a single native executable, `simumonde-scenario`,
a small public typed plan, this guide and SHA-256 checksums. It does not
include the operator console, agents, economy, renderer, or a medical
module. It is an offline infrastructure example, not P01 or a V1 release.

## Run after extraction

Verify the archive before extracting; the commands below use the tested
Linux x86_64 bundle:

```sh
sha256sum -c simumonde-native-core-scenario-x86_64-unknown-linux-gnu.tar.sha256
mkdir core-scenario
tar -xf simumonde-native-core-scenario-x86_64-unknown-linux-gnu.tar -C core-scenario
cd core-scenario
sha256sum -c SHA256SUMS
bin/simumonde-scenario init trial.bin 50 1 plans/smoke.plan
bin/simumonde-scenario advance trial.bin core-bundle-first-01 125
bin/simumonde-scenario advance trial.bin core-bundle-second-01 75
bin/simumonde-scenario status trial.bin
bin/simumonde-scenario export-causal trial.bin causal.bin 873
bin/simumonde-scenario replay-causal causal.bin
bin/simumonde-scenario replay-causal causal.bin draw
bin/simumonde-scenario verify-causal trial.bin causal.bin
```

The two inputs commit four simulation ticks and four observed events.
The first input leaves 25 ms of scheduler debt; the second consumes it.
The final registers are 8, 69, 0, 0. Repeat the first advance with the same
receipt key and input to retrieve its original state and draw without
writing or advancing again. The causal file is a read-only projection of
retained history; replay never modifies the checkpoint and can run
without it. The process does not need the plan again after initialization.

These commands require only the extracted native binary and a compatible
local runtime/filesystem, not Git, Python, Rust, a browser or a server.
The package is verified on Linux x86_64; other platforms are unverified.
Use a trusted writable folder supporting hard links and choose new
checkpoint and export names. Initialization and export refuse to replace
existing files. Use one writer per checkpoint, and avoid reusing keys
after the bounded receipt history has expired. Checksums are not signatures.

## Build and verify locally

```sh
cargo build --locked --release -p simumonde-core --bin simumonde-scenario
python3 scripts/package-native-core-scenario.py --bin-dir target/release \
  --output-dir dist-core --target x86_64-unknown-linux-gnu
python3 scripts/verify-native-core-scenario-bundle.py --bin-dir target/release \
  --target x86_64-unknown-linux-gnu
```

Packaging needs Python 3; the extracted archive verifier needs Python 3.12
or newer. These are build/test tools only. Identical executable and guide
bytes produce the same archive and checksum in independent output folders;
this is not a claim that independently built binaries always match.
