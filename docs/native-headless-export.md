# Build and export one headless native product

On a Linux machine with the repository's Rust toolchain and Python 3.12
or newer, choose exactly one package per invocation:

```sh
python3 scripts/export-native-headless.py core --output-dir dist-core
python3 scripts/export-native-headless.py gameplay --output-dir dist-gameplay
python3 scripts/export-native-headless.py social --output-dir dist-social
```

- `core`: deterministic typed scenario and causal replay, using only
  `simumonde-core`.
- `gameplay`: historical abstract gameplay meters, using only
  `simumonde-legacy-needs`. This is not a physiological model.
- `social`: the household routine demonstration, using just
  `navigation,behavior,social` on Agents and the Core dependency.
  Economy and gameplay needs are not included.

Choose an unused directory whose parent exists. The selector determines the
native Linux Rust target, compiles only the requested executable in a fresh
temporary Cargo target, checks the resolved crate set and active executable
features, and runs that package's actual offline extracted-binary verifier.
It then publishes its tar and SHA-256 sidecar without clobbering another
output. If an archive or unexpected file differs from the verified result,
it is not exported. The final JSON records the selected crate graph,
features, archive path and hash. An existing output directory, even an empty
one, is refused before a compile. Use a trusted local filesystem supporting
hard links. Only Linux x86_64 has been verified here.

Each extracted archive contains one native binary, its own quickstart and
public bounded sample. Once built, it can be used without the repository,
Git, Rust, Python or a running server. These independent tools are not P01,
the operator bundle, a whole-world release or a published release.

Run the real selector acceptance test (it compiles all three separately):

```sh
python3 scripts/tests/test_export_native_headless.py
```
