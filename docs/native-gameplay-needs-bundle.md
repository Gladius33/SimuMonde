# Standalone historical gameplay meters (Linux)

This optional archive contains the native abstract gameplay executable,
one tiny public sample and this guide. It does not contain the separate
headless-core bundle, navigation or economy, or P01. These are historical
0–100 game scores, not human health measurements.

## Run after extraction

Verify the archive before extracting; the commands below use the tested
Linux x86_64 bundle:

```sh
sha256sum -c simumonde-native-gameplay-needs-x86_64-unknown-linux-gnu.tar.sha256
mkdir gameplay
tar -xf simumonde-native-gameplay-needs-x86_64-unknown-linux-gnu.tar -C gameplay
cd gameplay
sha256sum -c SHA256SUMS
bin/simumonde-gameplay-needs init gameplay.bin 28800 4 74
bin/simumonde-gameplay-needs run gameplay.bin < samples/archived.steps
bin/simumonde-gameplay-needs status gameplay.bin
```

The bundled sample reproduces 13 archived inputs. It ends at simulated
second 140000 with hunger score 100, energy score 20 and the original
two fractional accumulator bit patterns. Run one observation in a
separate process with, for example:

```sh
bin/simumonde-gameplay-needs step gameplay.bin 140001 other
```

Use `rest-at-destination` only for an explicitly resting game character
at a destination; `other` is the alternative. Times must be nondecreasing
finite simulation seconds. The versioned gameplay checkpoint is not
interchangeable with any other SimuMonde bundle. Initialization refuses
any existing file; a corrupt file or failed batch does not change it.
Use one local writer on storage supporting hard links. Checksums are not
signatures or a power-loss guarantee.

The extracted executable needs a compatible Linux runtime and filesystem,
not Python, Rust, Git, a server or a browser.

## Build and verify locally

```sh
cargo build --locked --release -p simumonde-legacy-needs --bin simumonde-gameplay-needs
python3 scripts/package-native-gameplay-needs.py --bin-dir target/release \
  --output-dir dist-gameplay --target x86_64-unknown-linux-gnu
python3 scripts/verify-native-gameplay-needs-bundle.py --bin-dir target/release \
  --target x86_64-unknown-linux-gnu
```

Packaging needs Python 3; verification needs Python 3.12 or newer.
Identical binary and companion files produce the same archive and checksum
in separate directories. Linux x86_64 was tested; other targets are
unverified.
