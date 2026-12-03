# Build and export one headless native product

On a Linux machine with the repository's Rust toolchain and Python 3.12
or newer, choose exactly one package per invocation:

```sh
python3 scripts/export-native-headless.py core --output-dir dist-core
python3 scripts/export-native-headless.py gameplay --output-dir dist-gameplay
python3 scripts/export-native-headless.py social --output-dir dist-social
python3 scripts/export-native-headless.py paired --output-dir dist-paired
```

- `core`: deterministic typed scenario and causal replay, using only
  `simumonde-core`.
- `gameplay`: historical abstract gameplay meters, using only
  `simumonde-legacy-needs`. This is not a physiological model.
- `social`: the household routine demonstration, using just
  `navigation,behavior,social` on Agents and the Core dependency.
  Economy and gameplay needs are not included.
- `paired`: the standalone offline Central/East market scenario. Agents
  enables `economy,navigation,behavior,social` without default features,
  with Core as its sole Rust dependency. The packaged demo and read-only
  inspector verify closure, receipts of sales, paid arrears, freight and
  exact native economic continuation with no other SimuMonde bundle.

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

## Install one verified archive locally

For an **unprivileged Linux x86_64 GNU** user, the separate installer accepts
only the `core`, `gameplay`, `social`, and `paired` bundles from this exporter.
Leave the archive, its `.tar.sha256`, and `.tar.provenance.json` together.
Choose a fresh named directory under an existing directory you own that is
not group- or world-writable:

```sh
python3 scripts/install-native-headless.py \
  ./exports/simumonde-native-core-scenario-x86_64-unknown-linux-gnu.tar \
  --expect core --destination "$HOME/simumonde-core"
```

If you obtained the expected SHA-256 through an independent trusted channel,
also pass `--expect-sha256 <64-lowercase-hex-digits>`. The bundled hash and
provenance checks detect inconsistencies; they are not signatures or proof
that an unknown executable is trustworthy.

The installer captures bounded regular files without following source
symlinks, verifies the private snapshot with the existing strict inspector,
and writes only the allowlisted program, quick-start, sample and checksum
manifest. It never uses the tar path extractor, runs the installed program,
downloads dependencies, or edits an existing destination. The complete tree
becomes visible in one Linux `renameat2(RENAME_NOREPLACE)` publication. If the
syscall/filesystem does not support no-clobber rename, it refuses rather than
falling back; the setup also needs Python 3.12+ and normal Linux procfs.
This qualifies local installation visibility, not crash/power-loss recovery,
musl, Windows, macOS, OS package management, or authentication of an archive.

When you have independently decided to run the installed binary, read its
`QUICKSTART.md`. The installer test explicitly builds and packages all four real profiles,
installs them, then runs their native entry points from the new destination.
It also compares a second independent paired build's archive and inventory. Nothing is run by the installation command itself.

To verify the installed paired demo explicitly:

```sh
python3 scripts/install-native-headless.py   dist-paired/simumonde-native-paired-market-x86_64-unknown-linux-gnu.tar   --expect paired --destination "$HOME/simumonde-paired"
cd "$HOME/simumonde-paired"
bin/simumonde-paired-market demo split.state
bin/simumonde-paired-market inspect split.state
bin/simumonde-paired-market demo continuous.state --uninterrupted
cmp split.state continuous.state
```

This tests a bounded fictional ledger/food market, not real financial
transactions, complete regional legacy parity, or macOS/Windows installation.

## Re-verify an installed prefix without running it

Use the same trusted checkout and the original archive plus its checksum and
provenance sidecars. Keep the independently recorded archive SHA-256; a hash
read back from the files being checked is not an independent pin.

```sh
python3 scripts/install-native-headless.py "$archive" --expect paired \
  --verify-installed "$prefix" --expect-sha256 "$known_archive_sha"
```

This Linux x86_64 mode opens the prefix and expected subdirectories without
following symbolic links. It checks the complete entry set, expected owner,
file type, hardlink count, installed modes, sizes, and SHA-256 against the
canonical bundle; it reads and checks the corresponding provenance report.
Optionally pass `--expect-provenance-sha256 "$known_provenance_sha"` to pin
that exact report independently, including any checked-source declaration.
The JSON result contains both hashes, the file roster and the report's
source declaration when present. This checks an observed installed tree, not
a signature, release authorization, or an independent source rebuild. Use
`rebuild-check` for the separate source-to-archive check. Do not modify the
tree during verification; it is not a lasting lock or execution authorization.

The verifier never repairs, stages, installs, or runs anything. Keep sim
checkpoints and logs **outside** the prefix, so unrelated files cannot be
mistaken for installed content. To explicitly run the isolated paired
Base/East demo from a verified installation, choose a separate existing
state directory you own:

```sh
"$prefix/bin/simumonde-paired-market" demo "$state_dir/paired.bin"
"$prefix/bin/simumonde-paired-market" inspect "$state_dir/paired.bin"
```

`demo` requires a fresh checkpoint path. Neither command needs the installer
or changes the installed package files.

## Inventory an install you may want to remove

After a demo, the optional uninstall plan separates unchanged packaged files
from local files you should keep. **It does not delete anything.**

```sh
python3 scripts/install-native-headless.py "$archive" --expect paired \
  --plan-uninstall "$prefix" --expect-sha256 "$known_archive_sha"
```

The same pinned bundle and mandatory provenance sidecar define ownership
evidence. Only original regular, single-link files with the exact installed
mode, byte count and hash appear as `file_candidates` in the JSON report.
Locally modified files, unexpected entries, links, or untrusted subdirectories
appear in `preserve`; a missing expected entry appears in `missing`. A
foreign or untrusted subtree is never opened, and no directory is ever
suggested for deletion. The plan reports `removed: 0` and generates no shell
commands. It refuses to generate a partial inventory if an examined directory
contains more than 64 entries or changes during the scan. Use it as a
snapshot for manual review, not as permission for later automatic deletion.

The Ubuntu packaging job runs the four-profile installer acceptance, including
the installed paired demo and reopen, strict prefix verification and the
non-deleting uninstall plan. The Rust source test matrix runs separately on
Windows and macOS; neither the Linux bundles nor this installer are qualified
by those source jobs.
