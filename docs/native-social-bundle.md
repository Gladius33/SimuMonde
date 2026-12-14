# Standalone social household demonstration (Linux)

This optional archive contains the reduced native social executable, a
small public TSV of historical observations for its two cases and this
guide. The demo uses scheduled household decisions and navigation, not
economy, the abstract gameplay-needs library, a browser or graphics.
It is separate from the core, gameplay and operator archives, not P01
or a complete historical World.

## Run after extraction

Verify the archive before extraction. Example for the tested Linux x86_64
target:

```sh
sha256sum -c simumonde-native-social-x86_64-unknown-linux-gnu.tar.sha256
mkdir social
tar -xf simumonde-native-social-x86_64-unknown-linux-gnu.tar -C social
cd social
sha256sum -c SHA256SUMS
bin/simumonde-social init meeting.bin meeting
bin/simumonde-social advance meeting.bin 1
bin/simumonde-social status meeting.bin
bin/simumonde-social advance meeting.bin 5
bin/simumonde-social init absent.bin absent
bin/simumonde-social advance absent.bin 1
```

Every command is a separate process. In `meeting`, the first resident's
contact raises the household bond from 74 to 75 and the second chooses
the partner's home. In `absent`, the bond stays at 74 and the second
chooses the park. The runtime actually evolves both residents. The
included TSV is a reference result, not an input file or an archive
of playable World saves. Each 48-second simulation tick advances the
existing decisions and movement and emits TSV with stable IDs.

Use a separate new file when switching scenario; `init` refuses to replace
any existing file. `status` only reads. Valid advances are 1–240 ticks.
Use one writer per checkpoint and trusted local storage supporting hard
links. The checksum does not authenticate files or guarantee power-loss
recovery. The extracted binary needs no Git, Python, Rust or server.

## Build and verify locally

```sh
cargo build --locked --release -p simumonde-agents --no-default-features \
  --features navigation,behavior,social --bin simumonde-social
python3 scripts/package-native-social.py --bin-dir target/release \
  --output-dir dist-social --target x86_64-unknown-linux-gnu
python3 scripts/verify-native-social-bundle.py --bin-dir target/release \
  --target x86_64-unknown-linux-gnu
```

Use exactly these features: a build with economy or physiology deliberately
refuses to run. The packaging tools need Python 3 (3.12+ for verification).
Identical binary and companion files produce byte-identical archives and
checksums; only Linux x86_64 was verified here.

The extracted executable also accepts `backup SOURCE UNUSED_COPY` and
`recovery-verify PUBLISHED_FILE EXPLICIT_STAGE`. A backup keeps the exact
bytes of a validated standalone checkpoint and never replaces an existing
file. The read-only recovery report evaluates the specified paths
separately; even a valid staged file never replaces a missing published
file. Use these tools only in a private, quiescent directory.

`advance-at-rate FILE TICKS RATE` selects 0.25×–8× for one invocation.
For example, 1× advances six simulated seconds per tick; the next plain
`advance` still uses the demo’s default 8× (48 seconds per tick).

`upgrade-native-v1 OLD_FILE UNUSED_NEW_FILE` produces a new checked
checkpoint from a supported old native envelope. To explore a different
future without modifying the published save, use
`fork-advance SOURCE UNUSED_NEW_FILE TICKS RATE [IDS]`. It creates no
file when the requested advance is refused.

### Receiving a kit offline

Use the trusted project checkout's recipient tool and independently obtained
SHA-256 digests for both the archive and the Linux executable. With no
output option, it only inspects the archive. For example, as an unprivileged
user in a directory you own:

```sh
python3 -B scripts/install-native-social.py "$ARCHIVE" \
  --archive-sha256 "$ARCHIVE_SHA256" --native-sha256 "$NATIVE_SHA256" \
  --target x86_64-unknown-linux-gnu --install ./simumonde-social-installed
```

Add `--legacy-review` for the separate historical review kit. Use
`--verify-install` instead of `--install` to check the exact files and modes
in an existing directory without changing them. The installer will not
replace an existing directory or run any of the installed contents. A digest
printed beside the downloaded file is not independent proof of its origin.
This is a scoped household kit, not a full historical World import.
