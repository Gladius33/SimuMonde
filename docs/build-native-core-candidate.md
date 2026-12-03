# Build an offline core delivery candidate in one command

Use a clean trusted Git checkout at the **full revision you selected**, a
native Linux host with Python 3.12+, Git and the repository's Rust 1.100.1
toolchain already installed. No toolchain or system package is installed by
the command. Use an existing local output parent under your control and a
fresh directory name:

```sh
python3 scripts/build-native-core-candidate.py \
  --expect-revision "$trusted_full_git_revision" \
  --expect-target x86_64-unknown-linux-gnu \
  --output ./core-candidate
```

The target is the actual native Rust host, not a cross-target. A clean
checkout at the named revision is mandatory; the command refuses a revision
mismatch rather than switching branches, fetching or transforming a dirty
checkout. Cargo acceptance runs offline. Keep the two payloads separate:

- `runtime/`: core runtime archive, archive checksum and canonical build
  provenance. The existing checked-source exporter runs the runtime
  acceptance; pairing independently performs an offline exact rebuild.
- `source-sdk/`: target-independent source archive and checksum. The pairing
  verifies reconstructed source from Git, then runs the offline SDK library
  and independent consumer acceptance with the same native pinned toolchain.
- `candidate.json`: canonical pairing manifest with SHA-256 values, source
  revision, exact verification results and independent recheck instructions.

Only after all checks pass does the command expose the complete output
directory using an exclusive native rename. It will not overwrite a prior
candidate or fall back to a partial copy. Keep the trusted Git revision and
record the emitted hashes separately when transferring artifacts. Hashes
computed within the same local build are **not independent third-party pins**.
For verification after transport, supply hashes obtained independently of
the transferred directory as described in
[delivery preflight](native-core-delivery-candidate.md).

This is a technical candidate only. No signing, license selection, install
on a target system, tag, artifact upload, external publication or V1 approval.

Native acceptance:
`python3 -m unittest discover -s scripts/tests -p test_build_native_core_candidate.py -v`.
