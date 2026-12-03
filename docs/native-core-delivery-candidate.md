# Prepare a local standalone core delivery candidate

The preflight pairs one **native core runtime** and one **source SDK** built
from the same trusted Git revision. It leaves them as separate artifacts.
It only writes a machine-readable candidate manifest; it does not install
the pair, attach files, select licensing terms, publish, or create a release.

Use a clean trusted checkout at the selected revision, a native Linux host,
Python 3.12+, Git, and an already installed Rust/Cargo 1.100.1:

```sh
export RUSTUP_TOOLCHAIN=1.100.1 CARGO_NET_OFFLINE=true
revision=$(git rev-parse HEAD)
python3 scripts/export-native-headless.py core --expect-revision "$revision" --output-dir dist-runtime
python3 scripts/package-native-core-sdk.py export --expect-revision "$revision" --output-dir dist-sdk
```

Record the two archive SHA-256 values and the runtime
`.tar.provenance.json` SHA-256 through your trusted build/transfer process.
A hash just read from the same untrusted directory is not an independent
pin. Keep each archive's sidecars alongside it. On the matching native
host, with those recorded pins:

```sh
python3 scripts/prepare-native-core-candidate.py \
  --runtime "$runtime_tar" --runtime-sha256 "$known_runtime_sha" \
  --runtime-provenance-sha256 "$known_runtime_provenance_sha" \
  --sdk "$sdk_tar" --sdk-sha256 "$known_sdk_sha" \
  --expect-revision "$revision" --expect-target x86_64-unknown-linux-gnu \
  --output candidate.json
```

Use the actual native target shown by your trusted runtime build. This
preflight currently uses the native Linux runtime inspector. SDK source is
target-independent; its acceptance build and downstream example must run
with the same native host and pinned toolchain as the runtime proof.

The tool snapshots bounded regular inputs into private temporary storage.
It checks all three pins, the canonical runtime/member/provenance records,
and the exact source revision. It then **rebuilds the runtime offline**
from the checked revision and requires identical actual archive/provenance,
rather than treating a report as proof of origin. The SDK verifier separately
reconstructs the exact source archive and runs the isolated locked offline
library build and public-API consumer. The finalized canonical JSON names
the input files without machine paths, reports both proofs and a rerunnable
command template, and is published with no overwrite only after the checks.
Supply the actual locations of the retained artifacts to rerun the command
in a trusted checkout. A local rebuild is not a signature, hermetic build
attestation, or external release approval.

```sh
python3 -m unittest discover -s scripts/tests -p test_prepare_native_core_candidate.py -v
```
