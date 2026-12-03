# SimuMonde native demo bundle (pre-V1)

The bundle contains the Rust clock CLI, loopback-only clock server and
client, and the standalone native mobility demonstration. These are two
separate views of the work in progress, not the complete world or a V1
release. You need a bundle for your platform, IPv4 loopback, and a local
temporary filesystem with hard-link support.

## Try it after extraction

Verify the archive against the adjacent `.tar.sha256` file before
extracting or executing anything. From the extracted directory, run:

```text
python3 accept-native-demo.py
```

On Windows use `py -3 accept-native-demo.py` if Python is installed via the
Python Launcher. The acceptance script checks all bundled files against
`SHA256SUMS`, then runs the actual extracted executables. It checks clock
pause, restart, duplicate replay, and conflict over loopback HTTP. It
also verifies a navigation checkpoint loaded by a second process produces
the same trajectory as an uninterrupted 24-tick run. The script creates
and removes its own temporary directory.

For an interactive shell, the following examples use Unix paths. On Windows,
use `bin\simumonde-clock.exe`, `bin\simumonde-mobility.exe`, etc.

```text
bin/simumonde-clock init clock.checkpoint
bin/simumonde-clock advance clock.checkpoint demo-clock-00001 650
bin/simumonde-clock status clock.checkpoint
bin/simumonde-mobility save demo.nav 8 > first.tsv
bin/simumonde-mobility resume-file demo.nav 16 > rest.tsv
```

Use new checkpoint paths. `simumonde-clock init` refuses to replace an
existing path; `simumonde-mobility save` replaces its selected file.

## Build the bundle locally

In a checkout with the Rust toolchain installed:

```text
cargo build --locked --release -p simumonde-core --bins
cargo build --locked --release -p simumonde-agents --features navigation --bin simumonde-mobility
python3 scripts/package-native-clock.py --bin-dir target/release --mobility-bin-dir target/release --output-dir dist-demo --target x86_64-unknown-linux-gnu
```

Substitute the actual Rust target label. The optional mobility directory
enables the combined demo bundle; omitting it keeps the clock-only CLI
and archive unchanged. Packaging fixed executable and documentation bytes
twice into clean directories gives byte-identical uncompressed tar archives
and checksum files. This is not a claim that independently compiled binaries
from different platforms are identical.
