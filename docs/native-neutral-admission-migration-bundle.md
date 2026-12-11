# Optional Linux neutral admission migration kit

This kit projects a **single rectangular venue** and its FIFO from a SHA-pinned frozen historical v3 base or a pinned frozen journal capture. The legacy names `market` and `clinic` select known built-in geometry only. It does not import markets, healthcare, general gameplay state, or an entire World. It needs no archived source. Bare mode needs no Node; verified journal mode uses the packaged decoder and a locally installed Node.js 24. It does not repair historical compaction or transfer receipts.

Build the standalone runner using the project's pinned toolchain:

```sh
cargo build --locked --release -p simumonde-agents --no-default-features \
  --features navigation --bin simumonde-admission-venue
```

On native Linux x86-64 or AArch64, supply the independently obtained expected executable SHA-256 and actual Rust target:

```sh
python3 scripts/package-native-neutral-admission-migration.py \
  --native-bin target/release/simumonde-admission-venue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET" \
  --output-dir ./migration-dist
python3 scripts/verify-native-neutral-admission-migration-bundle.py \
  --native-bin target/release/simumonde-admission-venue \
  --native-sha256 "$TRUSTED_NATIVE_SHA256" --target "$NATIVE_TARGET"
```

The verifier builds twice, compares tar and sidecar bytes, and then qualifies the exact extracted allowlist with a synthetic frozen save and a real native checkpoint. It invokes bare mode with an empty PATH and paired mode with only Node on PATH. The verification needs installed Python, Node and the native Linux executable, not downloads. The ELF header checks architecture; the supplied target's compiler ABI label is not independently inferred.

Obtain the archive hash through a separately trusted channel before extracting a received kit. Its checksum sidecar does not establish trust. From a verified extraction, stop historical writers and keep the original save in a private local directory. Supply its independently obtained SHA-256, explicitly select the layout and place, and set a new checkpoint path:

```sh
python3 scripts/migrate-pinned-legacy-neutral-admission.py frozen.json fresh.bin \
  --source-sha256 "$TRUSTED_SOURCE_SHA256" --known-layout v0.4.126-base --place market \
  --native-bin bin/simumonde-admission-venue --native-sha256 "$TRUSTED_NATIVE_SHA256"
```

The handoff seeds and reads back the staged checkpoint using the exact pinned executable. A wrong pin, mixed venue state or an existing destination is refused. Pins are equality checks, not signatures or provenance. The source is not modified; this is a local package and not a public release or a power-loss guarantee.


For a verified frozen journal, replace the bare pin with
`--legacy-journal WORLD.json.journal --capture-pins TRUSTED_PINS.json`.
Use the included `audit-legacy-capture.py` to check a frozen pair against
the known materialized result without publishing. For a pending compaction
provide the explicit sibling `--legacy-compaction-intent`; when a successor
has already been published also supply the exact retained base via
`--legacy-compaction-predecessor`. Never fallback to bare mode when evidence
is incomplete. The verifier compares byte-exact native checkpoints from a
paired test capture and the independently supplied bare equivalent.

## Two-venue map variant

Build `simumonde-admission-map` with the same isolated `navigation`
profile. Use `--admission-map` with the packaging and verification tools
and pin that executable, not the single-venue executable. The two
variants use disjoint archive names and native checkpoint types.

From the extracted map kit:

```sh
python3 scripts/migrate-pinned-legacy-neutral-admission.py frozen.json map.bin \
  --source-sha256 "$TRUSTED_SOURCE_SHA256" --known-layout v0.4.126-base \
  --map-place market --map-place clinic \
  --native-bin bin/simumonde-admission-map --native-sha256 "$TRUSTED_NATIVE_SHA256"
```

The two required labels name only known rectangles; their argument order
does not change native place IDs. Both queues and all positions are
published together. Other venue records, mixed profiles and an existing
destination are refused. For a journal capture use the explicit trusted
capture pins instead of the bare hash, as above. The verification proves
byte-exact extraction and continuation, including closing one place
without changing the other queue. It is not a full World conversion.

### Publication directe avec une horloge neuve

Pour une variante complète à deux ou à cinq lieux, ajouter `--clock-ttl 3600`
à la commande de remise. Le kit convertit le plan, relit les deux
files, construit un fichier conjoint avec l'horloge du socle, le
rouvre dans un processus distinct, puis publie uniquement ce dernier
fichier sous un nom neuf. Aucune sauvegarde de plan intermédiaire
ne reste dans le dossier utilisateur. Le plan et son horloge
partagent leur état et une seule publication.

Ce mode exige un TTL explicite entre 0 et 86 400 secondes. Il conserve
l'instant source exact, y compris les secondes fractionnaires de la
sauvegarde v3. Les origines fractionnaires utilisent un nouveau format
et un temps absolu borné à 2^40 secondes pour conserver une résolution
inférieure à une milliseconde. Le format entier reste inchangé. Chaque
pas d'une seconde est calculé depuis l'origine et le nombre de pas,
sans accumuler les arrondis des pas précédents.

`simumonde-admission-map clock-origin CHECKPOINT` affiche, en lecture
seule, les bits binary64 de l'origine et du temps actuellement validé,
ainsi que la révision et le nombre de pas natifs. Pour une origine
fractionnaire, le plan de revue indique aussi les bits exacts. La
phase ne transpose ni la vitesse, ni la pause, ni les anciens reçus
du World. Si le plan initial ne peut pas être couplé,
si les empreintes sont fausses ou si la destination existe, rien
n'est publié. Les modes source nue et paire vérifiée restent distincts.

### Optional complete base geometry

The explicit `v0.4.126-base-full` layout requires these five
`--map-place` choices exactly once: `market`, `clinic`, `farm`,
`homes` and `depot`. It keeps the original two-place profile
`v0.4.126-base` unchanged. The full profile carries only neutral
admission geometry, positions, bounded queues and capacity overrides;
a saved domain effect or unknown venue still makes the projection fail.

For the same full selection and pinned source, run
`export-legacy-neutral-admission.py --emit-registry-manifest` to obtain
the frozen geometry, including the park with no capacity. Publish that
output through `simumonde-admission-map registry-create MAP NEW-REGISTRY`
only after the map migration has succeeded. Creation verifies that the
registry and map agree on all five admitted slots. The operations are
separate and cannot overwrite existing files; they are not a two-file
transaction. The stable identifiers, kinds, rectangles and limits are
retained here, not the historical display strings, services or HTTP route.

### Relecture d'un plan et d'un fichier reçu

Avec la même sélection complète et le même TTL, `--clock-preflight`
produit le plan sans publier. Passer le SHA-256 de cette sortie à
`--expect-clock-plan-sha256` avec une destination neuve. Pour lier aussi
la décision aux octets vérifiés du World et, en mode journal, à ses
compagnons, préférer `--clock-source-preflight` puis
`--expect-clock-source-plan-sha256`. Le plan plus large refuse une autre
capture même lorsqu'elle donne la même projection native.

Pour un fichier déjà reçu, ajouter `--verify-clock-seed` avec le plan
approuvé et ce fichier en position de destination. La vérification
reconstruit localement la graine exacte dans un répertoire temporaire,
sans recréer ni changer le fichier reçu. Un fichier qui a déjà reçu une
commande, même à temps simulé inchangé, n'est plus cette graine. Aucune
parité du World ni signature des données historiques n'est établie.

### Installer ou vérifier une copie reçue sans exécuter le kit

Depuis une copie de confiance des outils SimuMonde, utiliser
`scripts/install-native-neutral-admission-migration.py KIT.tar` avec
`--archive-sha256`, `--native-sha256` et `--target`. Obtenir les deux
empreintes séparément du kit ; son fichier de sommes ne suffit pas.
Ajouter `--admission-map` pour la variante carte. Sans autre option,
le script inspecte le paquet sans l'installer ni l'exécuter.

`--install NEW_DIRECTORY` installe sous un nouveau nom, dans un répertoire
privé de l'utilisateur ordinaire, jamais en remplacement. Le noyau Linux
et son système de fichiers doivent accepter la publication sans remplacement.
`--verify-install EXISTING_DIRECTORY` compare ensuite les fichiers,
leurs modes et l'inventaire au paquet exact, sans rien lancer ni corriger.

### Remise atomique de l'horloge et du registre complet

Pour le profil complet seulement, ajoutez `--clock-bundle` à la commande
de revue `--clock-source-preflight`, en gardant la sélection des cinq
lieux, l'origine de confiance, l'exécutable épinglé et le TTL. Le plan
identifie désormais les octets du registre en plus de la source et du
plan d'admission. Le plan de l'horloge seule n'est pas interchangeable.

Pour la remise, remplacez `--clock-source-preflight` par un chemin neuf
et `--expect-clock-source-plan-sha256` avec l'empreinte du plan de bundle
revu ; gardez `--clock-bundle`. Le résultat est un unique fichier natif
lisible via `bundle-catalogue`. Les fichiers intermédiaires ne sont pas
livrés : le kit vérifie le catalogue et la restauration exacte de
l'horloge avant de rendre le bundle visible. Sans sortie intermédiaire,
un échec ou une destination déjà présente ne remplace rien.

Pour vérifier un bundle reçu, ajoutez `--verify-clock-bundle` à la
même commande épinglée. Les octets sont comparés à un bundle reconstruit
en privé depuis la source approuvée ; le bundle existant n'est pas
réécrit. Cette vérification ne permet pas de substituer une source
réencodée ni de certifier la provenance du fichier.

### Continuer une copie reçue sans toucher à l'original

Une remise complète validée peut servir de point de départ à une
nouvelle branche d'exécution :

```text
simumonde-admission-map bundle-fork-advance RECU NOUVEAU CLE REVISION 1000 running
```

La commande vérifie la révision, le registre et les reçus natifs,
avance l'horloge et les files, puis publie un seul fichier portant le
registre, les files et les reçus. Il n'y a pas de restauration
intermédiaire du fichier d'horloge. Une clé déjà enregistrée avec les
mêmes arguments renvoie son reçu, sans créer de fichier. Une ancienne
révision avec une nouvelle clé, une clé réutilisée avec d'autres
arguments et une destination existante sont refusées. Le fichier reçu
reste immuable. Cette opération ne réconcilie pas deux branches
indépendantes et ne transforme pas le registre neutre en World historique.

Pour une remise entre deux machines Linux, le kit carte contient aussi
`scripts/fork-pinned-neutral-admission-bundle.py`. Avec la même commande :

1. Donner le bundle source et son SHA-256 obtenu séparément, le binaire
   natif et son SHA-256, puis `--key`, `--revision`, `--elapsed-ms`
   et `--mode`. Sans option de sortie, le script ne publie rien et
   retourne les effets proposés avec les empreintes des entrées.
2. Examiner cette sortie et passer son SHA-256 avec
   `--expect-review-sha256`, puis `--publish NOUVEAU`. L'état candidat
   est relu avant une publication exclusive ; une clé rejouée ne crée
   aucun fichier.
3. Remplacer `--publish` par `--verify-existing REÇU` pour comparer
   les octets à ceux recalculés. Une autre clé peut donner le même
   catalogue affiché : elle est tout de même refusée à la vérification.

Les empreintes n'établissent ni une signature ni un droit de modifier une
source. Utiliser un dossier local privé. Aucun accès réseau, historique de
World original ou service de domaine n'est nécessaire à cette continuation.
