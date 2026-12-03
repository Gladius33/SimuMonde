# Source SDK for a trusted Rust module

The SDK is the library-only `simumonde-core` crate, intended as a local Rust
**path dependency**. It is not the installed scenario executable, an agent
workspace, a dynamic module loader, or an external package publication.

From a trusted checkout, using Python 3.11+ and preinstalled Rust/Cargo
1.100.1:

```sh
revision=$(git rev-parse HEAD)
python3 scripts/package-native-core-sdk.py export \
  --expect-revision "$revision" --output-dir dist-core-sdk
archive=dist-core-sdk/simumonde-core-sdk-0.1.0.tar
python3 scripts/package-native-core-sdk.py verify "$archive" --expect-revision "$revision"
```

The version appears in the export JSON if it changes. The exporter reads the
selected tracked Git blobs, not uncommitted workspace files. It writes one
deterministic uncompressed USTAR and an adjacent SHA-256 sidecar under a
fresh directory; an existing destination is an error. The SDK contains
only library Rust sources, an independent Cargo manifest, its generated
locked single-package graph, a revision declaration and a checksum manifest.
It omits executable targets, examples, tests, other workspace crates and
historical archives or private files. It does not choose or add licensing
terms.

The verifier uses the independently selected trusted revision, checks the
archive and sidecar, and compares the entire archive against byte-for-byte
canonical output from that revision before any artifact-derived code is
compiled. It materializes only those exact members in a temporary directory.
A locked offline build checks that the SDK is one library with no
dependencies or active optional features. It then builds a separate consumer
whose only dependency is that extracted crate, and verifies a neutral
extension's state advances and reopens via the public API (`1, 2, 2, 3`).
It leaves the artifact untouched. A checksum, revision declaration and
local comparison are not a signature, license grant or trust policy.

## Use the verified SDK in a downstream project

After the trusted package has been validated, extract it to a new directory.
No parent SimuMonde repository is needed for the offline SDK build:

```sh
mkdir ./local-core-sdk
tar -xf "$archive" -C ./local-core-sdk
(
  cd ./local-core-sdk
  rustup run 1.100.1 cargo build --locked --offline --no-default-features --lib
)
```

In a sibling trusted Rust package, add:

```toml
[dependencies]
simumonde-core = { path = "../local-core-sdk", default-features = false }
```

The caller's package has its own lockfile; generate it offline or keep the
reviewed existing lockfile as appropriate. Do not copy the full SimuMonde
workspace lockfile into the caller's project. The toolchain must already
be installed. The SDK source format is target-independent; the measured
compile/run acceptance here is local, not a declaration of qualification
on every possible host.
