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

## Confirm a receipt on another installation

Place a copy of the complete published V2 checkpoint in a writable recipient
folder, separate from the installed application. Give the recipient the exact
receipt key and elapsed milliseconds independently. Use a trusted native
bundle that advertises `verify-advance-receipt`:

```sh
bin/simumonde-scenario verify-advance-receipt received.bin core-bundle-first-01 125
```

The expected result is
`{"schema":"simumonde-scenario-advance-receipt-v1","matched":true}`.
Inspection needs neither the producer, its plan nor a writer lease.
It does not replay the advance, create files or edit the checkpoint.
A wrong interval, a missing or expired receipt, or an unsupported
checkpoint is refused. A match proves that the exact receipt is still
retained in these bytes, not who produced the checkpoint or whether it is
the newest copy. Verify a separately trusted checkpoint hash if provenance
matters.

## Atomic workload and an independent fork

Use the same extracted binary and choose fresh output names. A workload is a
UTF-8 text file with one receipt key and elapsed interval in milliseconds
per nonblank line. A complete valid workload saves all intervals together.
Replaying all retained keys yields the original responses; mixing fresh and
retained keys or failing a later plan instruction publishes nothing.

```sh
printf '%s\n' 'core-bundle-first-01 125' 'core-bundle-second-01 75' > two-intervals.workload
bin/simumonde-scenario init batch.bin 50 1 plans/smoke.plan
bin/simumonde-scenario advance-workload batch.bin two-intervals.workload
bin/simumonde-scenario verify batch.bin trial.bin
bin/simumonde-scenario fork batch.bin branch.bin
bin/simumonde-scenario verify branch.bin batch.bin
bin/simumonde-scenario advance branch.bin core-bundle-fork-01 50
bin/simumonde-scenario verify branch.bin
```

With the same seed, plan and receipts as the sequential example, the new
`batch.bin` matches `trial.bin` byte for byte. `verify` reads only published
native checkpoints; an optional reference must be valid and exactly equal.
`fork` preserves the validated state and receipt history in a new file without
overwriting a destination. The last advance moves only the branch to tick 5;
the batch and trial remain at tick 4 and will no longer match the branch.
Verification of retained history is not authentication.

## Preview alternatives before committing

```sh
printf '%s\n' 'core-split-first-001 50' 'core-split-second-01 150' > split.workload
printf '%s\n' 'core-combined-one-01 200' > combined.workload
bin/simumonde-scenario preview-alternatives batch.bin split.workload combined.workload
```

The two predictions start from the same exact saved state without writing
anything. The report compares samples at equal cumulative elapsed inputs;
only observed frontiers are compared, and duplicate times from zero-ms
steps are kept. To compare two separate validated native checkpoints at
the same initial clock, run
`bin/simumonde-scenario preview-paired-checkpoints left.bin right.bin split.workload`.
All receipt keys must be fresh in each evaluated scenario. None are consumed.

## Cooperating writers

The default `advance` and `advance-workload` commands hold the same
nonblocking directory lease as their `-guarded` variants. They accept
historical native V1 envelopes as before: a retained reply does not
rewrite the file, and a fresh successful publication writes V2.
The `-guarded` variants require V2 and additionally check that the
published bytes stay unchanged while staging the replacement.

The first cooperating writer creates an empty `.simumonde-writer-lock`
file shared across that directory; leave it in place. `WriterBusy`
consumes no receipt and publishes nothing. Read-only commands can still
inspect the last complete publication. Use private local directories:
the lease does not protect against a different tool ignoring it, path
aliases across directories, unreliable locking, or loss of power.

## Build and verify locally

```sh
cargo build --locked --offline --release -p simumonde-core --no-default-features --bin simumonde-scenario
python3 scripts/package-native-core-scenario.py --bin-dir target/release \
  --output-dir dist-core --target x86_64-unknown-linux-gnu
python3 scripts/verify-native-core-scenario-bundle.py --bin-dir target/release \
  --target x86_64-unknown-linux-gnu
```

The verifier can build from a fresh isolated target, audit the resolved core-only
package graph, and execute the extracted package itself:

```sh
python3 scripts/verify-native-core-scenario-bundle.py --build
```

Packaging needs Python 3; the extracted archive verifier needs Python 3.12
or newer. These are build/test tools only. Identical executable and guide
bytes produce the same archive and checksum in independent output folders;
this is not a claim that independently built binaries always match.

## Verify an archive you received

Given an archive and its **independently trusted** SHA-256, this command
verifies the exact bytes before staging fixed members in a private temporary
directory. Then it runs the same native accept/restart checks as the build
verifier, without Cargo, Git, or repackaging the input:

```sh
python3 scripts/verify-native-core-scenario-bundle.py \
  --archive simumonde-native-core-scenario-x86_64-unknown-linux-gnu.tar \
  --expected-sha256 TRUSTED_SHA256 --target x86_64-unknown-linux-gnu
```

This executes the pinned native binary. Use it only with a digest and binary
from a source you already trust; even a matching adjacent checksum is not a
signature. It leaves the input archive untouched. The result covers the
bundled example and checkpoint contract, not historical World parity or
independent build reproducibility.

## If a native scenario response is lost

A write or flush error on stdout is reported as a command failure. It does
not roll back a checkpoint already published. For a plain `advance` or
`advance-workload`, retain the original command keys and exact durations.
If these receipts are still retained, retry those same inputs, not fresh
keys. To verify the state independently, replay the inputs from a trusted
pre-command copy and use `verify LIVE EXACT_REFERENCE`; it compares native
checkpoint bytes without changing either file. A missing receipt is not
proof that a command never ran.

## If a reviewed workload acknowledgement is lost

Retry the same reviewed inputs with `retry-reviewed-workload` (live
checkpoint, reference checkpoint, workload, candidate),
or `retry-reviewed-workload-bundle` (live checkpoint and reviewed bundle).
With the cooperative writer lease held, the command either publishes the
candidate from the original exact reference, returns `already-exact`
without rewriting, or refuses any other state, even a later receipt
that did not advance simulated time. It does not roll back or prove who
made an identical earlier publication. The original strict commit
commands still refuse retrying against an already changed checkpoint.

### Bifurquer depuis un aperçu relu

Sur une sauvegarde arrêtée dans un répertoire privé, conserver d'abord une
copie exacte avec `fork`. Préparer une liste de commandes fraîches (clé de reçu
et durée en millisecondes par ligne). Garder la copie et le fichier de revue
inchangés :

```sh
simumonde-scenario fork source.sim source-revue.sim
simumonde-scenario preview-reviewed-fork source.sim source-revue.sim variante.txt > apercu.json
# Relire apercu.json avant de créer la variante.
simumonde-scenario check-reviewed-fork-plan source.sim source-revue.sim variante.txt apercu.json
simumonde-scenario fork-reviewed-plan source.sim source-revue.sim variante.txt apercu.json variante.sim
simumonde-scenario verify-reviewed-plan source-revue.sim variante.txt apercu.json variante.sim
```

La création refuse une source modifiée, une commande qui ne reproduit pas
l'aperçu, ou une destination existante. Si l'accusé de création manque,
la vérification reconstitue la branche et ne modifie aucun fichier. Elle
n'a pas besoin de la source vivante : elle utilise la copie relue. Conserver
la sortie originale en octets, sans réécriture de l'éditeur ni changement de
fin de ligne. L'aperçu engage l'ordre et le résultat des commandes, pas les
commentaires du fichier ni l'identité de la personne qui l'a relu.

### Evidence for a detached restart

The current recipient verifier reports `detached_journal` only after a fresh
process proves that an independently retained initial checkpoint and ordered
command journal reconstruct the exact saved state and all receipts. It rejects
a truncated or reordered journal. It also reports `detached_causal_resume`:
a stopped checkpoint pair and an older trace plus the newer checkpoint produce
the same two unseen events from the exact consumed cursor. An incorrect cursor
is refused. All evidence files are temporary and remain byte-identical across
read-only checks. These are native neutral archive checks, not migration of a
historical World, provenance of a submitted journal, or a power-loss proof.

## Vérifier deux rythmes de réveil

`verify-wakeup-equivalence ORIGINE JOURNAL_A SAUVEGARDE_A JOURNAL_B SAUVEGARDE_B`
reconstruit séparément les deux publications depuis la même origine et
compare chacun des reçus aux octets publiés. Le résultat établit l’égalité
du temps fourni, du nombre de ticks, de la dette, des registres et de
l’état du générateur pseudo-aléatoire sans imposer des reçus identiques
entre les parcours. Tout temps écarté ou trou d’horloge est refusé.
Une publication manquante ou un journal différent donne une erreur sans
sortie partielle ni écriture. Le parcours du paquet utilise 125 + 75 ms
contre quatre réveils de 50 ms et ne prouve ni l’authenticité des données
d’entrée, ni la parité complète du World historique (cas 249).

Pour `resume-journal-prefix`, un destinataire neuf présente l’origine
exacte comme frontière avec le compteur 0 : il reçoit toutes les réponses
vérifiées. Un destinataire à jour présente la publication finale exacte
comme frontière et le nombre total de commandes consommées : il reçoit
une liste vide après reconstruction complète, même si les derniers reçus
n’ont pas avancé le tick. Le compteur (0 à 32) reste indépendant des deux
fichiers. Aucun de ces parcours ne consomme, n’acquitte ou ne crée un reçu.
`verify-journal-prefix` conserve sa frontière strictement intermédiaire.
