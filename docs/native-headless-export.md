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
It then publishes its tar, SHA-256 sidecar and build inventory without
clobbering another output. If an archive or unexpected file differs from the verified result,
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

## Inspect an exported archive without unpacking it

```sh
python3 scripts/export-native-headless.py inspect \
  dist-social/simumonde-native-social-x86_64-unknown-linux-gnu.tar --expect social
```

This Linux inspection path requires Python only, not Rust, Git or a
matching machine for the archived executable. It reads the tar and the
adjacent `.tar.sha256`, never extracts or executes anything, and emits
JSON containing the recognized profile, declared target, format and
member sizes and SHA-256 hashes. Omit `--expect` to identify a known
profile from its canonical filename and verify the corresponding contents.

The inspector accepts the selector's bounded USTAR V1 format (up to 32 MiB),
canonical member order and metadata, exact manifest and outer checksum,
and the matching Linux ELF class/architecture and lightweight program marker.
It checks the public quickstart and sample against the corresponding
revision in this checkout; use the inspector revision that matches the
bundle if those companion files change. Extra, linked, noncanonical or
unknown members/layouts are refused. Checksums and markers detect
mismatches and corruption; they do not prove executable authenticity,
authorization, Cargo features, or absence of malicious code. Use the
separate export path to rebuild and execute the isolated verifier.

## Audit the build inventory

New exports include a separate `.tar.provenance.json` report next to the
tar and its SHA-256 sidecar. The exporter checks the resolved graph from
selected, locked Cargo metadata against the compiled executable target
and feature set before reporting it. The canonical JSON contains the
target, Rust/Cargo versions, selected Rust crate versions and dependency
edges, and exact archive and member hashes. It omits absolute paths, raw
Cargo package IDs, timestamps, repository history and private configuration.

```sh
python3 scripts/export-native-headless.py inspect \
  dist-social/simumonde-native-social-x86_64-unknown-linux-gnu.tar \
  --expect social --with-provenance
```

This optional read-only check compares the report to the inspected archive
and this checkout's supported profile inventory. It refuses incompatible
profiles, unknown schema fields and mismatched versions, features or
hashes. Prior archives without a report still work with plain `inspect`.
Identical selected metadata/toolchain and packaged bytes generate identical
report bytes. Use plain inspection for format checking, the provenance
option for inventory consistency, and a fresh export to obtain a report
observed from a real build.

The report covers the selected Rust workspace crates and packaged files.
It does not inventory operating-system runtime libraries or build-host
software. It is unsigned, does not independently attest the reported
compiler for someone else's prebuilt binary, and does not declare or
evaluate licensing.

### Vérifier une révision source et refaire le paquet

Le mode optionnel `--expect-revision` exige l’identifiant Git complet du
`HEAD` du dépôt local. Il refuse les fichiers modifiés, absents ou non suivis
dans le périmètre de construction, puis construit une copie temporaire des
octets comparés à Git : manifestes/lockfile, code des crates du workspace,
configuration Cargo et Rust locale suivie, scripts du profil et leurs
exemples/guides publics. Choisir un nouveau répertoire de sortie **hors** de
ce périmètre. Il n’interroge ni service Git distant ni historique privé.

```sh
revision=$(git rev-parse HEAD)
python3 scripts/export-native-headless.py core --expect-revision "$revision" --output-dir /tmp/headless-core-checked
python3 scripts/export-native-headless.py rebuild-check /tmp/headless-core-checked/simumonde-native-core-scenario-*.tar --expect core --expect-revision "$revision"
```

Le rapport canonique ajoute un identifiant de révision et une empreinte
SHA-256 d’une liste triée des chemins relatifs, modes Git et empreintes des
fichiers du périmètre. Aucun contenu Git hors périmètre, chemin machine ou
horodatage n’entre dans cette empreinte. `inspect --with-provenance` reste
utilisable sans Git et ne confirme que la structure de cette déclaration.
`rebuild-check` compare l’empreinte du paquet entier et la provenance
canonique d’une nouvelle compilation locale, sans toucher à l’original.
Cette concordance ne signe pas le paquet, ne vérifie pas la publication
du commit et ne constitue pas un environnement de compilation hermétique :
le système, la configuration Cargo externe et l’outillage restent locaux.
