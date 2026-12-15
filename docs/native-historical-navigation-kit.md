# Kit Linux : reprise native d'une navigation historique

Ce kit prend une sauvegarde v3 d'une géométrie Base ou Est déclarée et
conserve dans un seul checkpoint le trajet, les routes fermées,
les demandes d'admission et l'horloge de navigation. Aucun World
complet, export économique, module médical, serveur ou navigateur.

Pour une installation vérifiée, appeler l’installateur depuis une copie
de confiance du dépôt. Utiliser un compte non privilégié et un répertoire
parent privé existant. L'empreinte doit avoir été obtenue indépendamment
de l'archive et de son fichier de contrôle :

~~~sh
python3 scripts/install-native-historical-navigation.py \
  simumonde-native-historical-navigation-x86_64-unknown-linux-gnu.tar \
  ./navigation-installee --target x86_64-unknown-linux-gnu \
  --archive-sha256 TRUSTED_ARCHIVE_SHA256
~~~

L’installateur refuse un dossier de destination déjà occupé (même un lien),
un fichier inattendu ou une archive non canonique. Il publie le dossier en
une seule opération Linux, sans exécuter son contenu. L’empreinte du
binaire est indiquée dans le résultat ; elle ne qualifie pas sa
compatibilité avec les bibliothèques de l’hôte. L’installation n’est pas
une garantie contre une coupure d’alimentation.

Les commandes ci-dessous s'exécutent depuis l'archive extraite et
vérifiée. Obtenir l'empreinte du kit et celle du binaire par un canal
de confiance, pas en recalculant l'empreinte d'un fichier suspect.

~~~sh
python3 scripts/migrate-pinned-legacy-navigation.py frozen.json \
  --known-layout v0.4.126-base --source-sha256 TRUSTED_SOURCE_SHA256 \
  --publish navigation.bin --native-bin bin/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256
bin/simumonde-historical-navigation status navigation.bin
bin/simumonde-historical-navigation advance navigation.bin operation-test-0001 100
bin/simumonde-historical-navigation backup navigation.bin backup-native.bin
~~~

Pour une paire v3 gelée, remplacer l'empreinte de source nue par
`--legacy-journal frozen.json.journal --capture-pins TRUSTED_CAPTURE.json`.
Utiliser `scripts/audit-legacy-capture.py` pour comparer une capture
à la copie matérialisée. La source nue ne nécessite ni Node ni
compilateur. Le mode journal utilise Node.js 24 et le décodeur inclus.
Une destination déjà occupée, un mod inconnu ou une preuve modifiée
ne peuvent pas publier un checkpoint.

### Reprendre une coupe v2 revue avec route fermée et file d’admission

Seulement pour une source nue de Base contenant du mouvement explicite,
une fermeture connue, une capacité active dérogatoire et une file d’entrée
non vide. Préparer d’abord le plan, dans un répertoire privé :

~~~sh
python3 scripts/migrate-pinned-legacy-navigation.py frozen-v2.json \
  --known-layout v0.4.126-base --early-v2-reader-road-admission-cut \
  --source-sha256 TRUSTED_SOURCE_SHA256 --preflight-exact-source \
  --native-bin bin/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256 > plan-v2.json
~~~

Relire le plan. Après validation, relancer avec les mêmes arguments en
remplaçant `--preflight-exact-source` par `--publish navigation-v2.bin
--expect-source-plan-sha256 REVIEWED_PLAN_SHA256`, sans la redirection.
Utiliser l’empreinte des octets exacts du plan relu, pas un JSON reformatté.
Pour contrôler une publication déjà reçue, remplacer `--publish` par
`--verify-existing` avec la même empreinte. Cette vérification ne rejoue
aucun pas. Une modification même purement textuelle de la source impose
une nouvelle revue. Les profils v2 plus étroits refusent cette coupe.

Le test du kit installé utilise une source v2 synthétique et une coupe v3
équivalente, en environnement vide de Node et du dépôt sur le PATH.
Les deux résultats concordent à l’installation puis après le premier pas.
Ce test de livraison complète la comparaison séparée avec le lecteur
historique épinglé. Il ne valide ni un ancien producteur v2 ni tout le World.

Le kit concerne une seule architecture Linux et exige Python.
Contrôler la compatibilité effective sur son hôte ; l'empreinte
ne prouve ni l'ABI du compilateur ni la provenance. Les fichiers
restent locaux et une sauvegarde n'est pas une garantie contre une
coupure d'alimentation. Utiliser un dossier privé et un seul écrivain.

Le producteur construit l'artefact reproductible et vérifie
indépendamment son contenu extrait :

~~~sh
python3 scripts/package-native-historical-navigation.py \
  --native-bin target/release/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256 --target x86_64-unknown-linux-gnu \
  --output-dir dist
python3 scripts/verify-native-historical-navigation-kit.py \
  --native-bin target/release/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256 --target x86_64-unknown-linux-gnu
~~~

La preuve compare deux constructions identiques, valide la liste
fermée des fichiers, puis ouvre dans l'extraction la même source nue
et une paire de référence. Elle vérifie les routes fermées et les
files, leur continuation identique octet pour octet, un reçu rejoué
sans écriture et une copie de secours qui avance indépendamment.
Aucune archive historique privée n'est dans le kit.

Le script de migration accepte `--known-layout v0.4.126-east` lorsque
la source gelée contient son unique marqueur de géométrie. Ce
marqueur ne transfère aucun compte : seules les coordonnées,
la capacité et la file de ce rectangle sont reprises.

### Après l’interruption d’une commande native

Arrêter tous les écrivains. Avec la géométrie d’origine connue, exécuter
`bin/simumonde-historical-navigation recovery-verify base FICHIER ETAPE_EXPLICITE`.
Le rapport examine les deux fichiers sans en modifier ni en promouvoir aucun.
Seul le chemin publié peut être rouvert. Pour interroger un ancien `advance`
sans le rejouer, utiliser `receipt-check base FICHIER CLE DUREE_MS` ou
`receipt-check-list base FICHIER` avec une ligne `CLE<TAB>DUREE_MS` par commande.
Remplacer `base` par `east` pour la géométrie Est. L’absence de reçu conservé
ne prouve pas qu’une commande n’a jamais été exécutée. Le kit couvre seulement
la navigation importée et ne garantit pas la reprise après une coupure de courant.

### Vérifier avant une publication

Remplacer `--publish navigation.bin` par `--preflight`, en gardant les
mêmes empreintes de confiance, options de capture et géométrie. Le véritable
moteur valide la reprise en mémoire. Le script émet un JSON canonique
sans coordonnées, trajets ni identifiants de résidents, et ne crée aucun
checkpoint. Une simple sortie de projection TSV n’est pas cette preuve.

Après relecture, calculer le SHA-256 des octets exacts de ce JSON, y
compris le saut de ligne final. Le transmettre à la commande de publication
avec `--expect-plan-sha256`. Le script reproduit la vérification avec
le même exécutable et les mêmes octets projetés avant de préparer la
publication exclusive. Une divergence refuse toute publication. La
preuve porte sur les champs repris, pas sur les données écartées ou
sur la provenance du fichier historique ; les empreintes des sources
et de l’exécutable restent requises.

### Observer des trajets entre plusieurs sauvegardes

`bin/simumonde-historical-navigation observe-travel base < observations.tsv`
lit des sauvegardes natives déjà publiées. Pour chaque ligne, indiquer un
chemin, une tabulation puis des identifiants stables séparés par des virgules
(ou `-` pour ne sélectionner personne). Une ligne correspond à un instant
strictement postérieur au précédent. Utiliser `east` pour la géométrie Est.
La population et la graine doivent être identiques ; cela ne prouve pas
que les deux sauvegardes partagent une même lignée. Aucune découverte de
fichiers, écriture, ou modification du moteur n’a lieu.

Le moteur écarte les trajets impossibles ou déjà arrivés au seuil de 18
unités sur le dernier segment. Il mesure seulement les intervalles
d’immobilité vus dans les sauvegardes, sans déduire ce qui s’est passé entre
les observations ni prolonger un intervalle jusqu’à une disparition.
La sélection est à la charge de l’appelant. Ni faim, ni activité métier,
ni économie n’est calculée par ce diagnostic. Les sorties agrégées
ne contiennent ni chemin, ni identifiant, ni position. Les comparaisons
locales 154–157 utilisent le diagnostic archivé avec les mêmes identifiants
fournis en entrée, pas un portage des décisions historiques.

### Contrôler une capacité sans faire avancer le moteur

`bin/simumonde-historical-navigation admission-report base FICHIER SEUIL_SECONDES`
présente la charge reconstruite au même instant que le checkpoint. Chaque
ligne `place` contient le nom, les occupants, la capacité effective, le
dépassement, la taille de file, l’attente maximale, l’attente moyenne et le
nombre d’attentes au moins égales au seuil. Les occupants restent comptés
si la capacité tombe à zéro. Un espace ouvert comme le parc n’a pas de
file d’admission et ne figure pas dans ce rapport.

`bin/simumonde-historical-navigation admission-preview base FICHIER ID X Y`
vérifie les portes d’entrée sur le segment entre la position du résident
et le point proposé. Les raisons sont `closed`, `at-capacity` ou
`behind-queue`, dans l’ordre des lieux de la géométrie. `clear` veut
seulement dire qu’aucune de ces portes ne bloque ce segment. Ce n’est ni
un calcul de route ni une réservation de place, et cela ne garantit pas
le déplacement. Utiliser `east` pour la géométrie Est. Les deux commandes
laissent le checkpoint inchangé, sans avancer le temps ni renouveler une
demande.

### Donner une observation à un consommateur de rendu

`bin/simumonde-historical-navigation render-frame base FICHIER all` produit
le format binaire existant `SMRFRM01` sur la sortie standard. Remplacer
`all` par une limite de 1 à 500 sélectionne les premières lignes visibles
dans le disque observateur de 900 unités, dans l’ordre stable des résidents.
`render-frame-verify base FICHIER SELECTION < frame.bin` vérifie exactement
les octets pour ce checkpoint publié et cette sélection. Toute troncature,
branche incompatible ou divergence (y compris les octets en trop) échoue.

`render-trace base SELECTION` prend un chemin explicite par ligne et
concatène des trames existantes. Au plus 128 observations, 64 Kio en entrée
et 2 Mio en sortie. Temps simulé et compteur de ticks doivent progresser.
Une liste invalide ne produit aucune trame. Les mêmes graine, population
et géométrie sont requises, mais ne prouvent pas la lignée du scénario.
Deux vues au même tick peuvent être lues séparément par `render-frame`.
Utiliser `east` pour la géométrie Est. Une trame est une lecture du moteur,
jamais une sauvegarde, une preuve de provenance ou une équivalence avec
le navigateur historique. Aucune interface n’est fournie.

### Admission at a full building, then departure

The pinned archive suite runs original occupancy cases 158, 160 and 174.
Case 158 also runs against the Rust occupancy object with the original
two-resident, one-place geometry. For case 160 the same scheduled Rust
navigation owner controls both a moving resident and the occupancy constraint
at two actual v3 venues (market geometry and clinic geometry, without any
business or clinical rule). Initially it refuses the arrival and retains a
request. The existing occupant exits and the waiting resident enters on a
later tick. The two worlds agree on time, tick, exact binary32 positions,
physical loads, capacities and queue lengths over six cuts each, reopening
the native owner for every command. This is native movement plus admission,
not two independent checkpoints informally compared.

The same gate refuses the five original malformed queue shapes from case
174, including an unknown venue and a duplicate empty queue row. It refuses
both fresh and occupied output paths; historical input bytes and the
existing checkpoint are untouched. These are three historical case
verifications, not numbered feature additions or full World equivalence.

### Edit two capacities in the same committed navigation state

```sh
simumonde-historical-navigation admission-capacity-pair base SAVE KEY EXPECTED_TICK market 0 clinic 2
```

This changes both limits in one publication and returns a single receipt.
The existing occupants remain in place; closing one venue clears only its
waits. No time advances. A new request at the wrong tick, duplicate place,
unknown place or invalid limit cannot publish either change. The tick guard
does not order different controls issued at the same tick.

Retry with the exact same key, original expected tick and same two rows
(in either order) to read the old receipt without reapplying changes. A
different payload under that key is refused. Replaying a receipt after newer
commands does not describe the current limits. This updates physical
admission only; it does not migrate any economic or clinical rule.

If the reply cannot be read, use the same arguments with
`admission-capacity-pair-check` instead of resubmitting the write. It reads
only the exact committed file. A matched result distinguishes the previously
recorded limits and tick from the capacities at the current published tick.
A conflict means the key binds different arguments. Unknown or evicted
does not establish that the write never happened. No receipt is created,
no staged path is accepted, and no existing command is replayed. A
matching visible publication does not prove durability after power loss.

### Monotone travel observation frontier

A read-only `observe-travel` trace now rejects a newer snapshot when a resident
present and eligible in both consecutive observations has an older
`lastUpdate` than in the previous one. The complete sample is refused before
the tracker modifies episodes or counts. The batch emits no partial summary.
Equal update times remain valid. After a resident is absent from the selection
there is no inferred continuity over the unobserved span.

This strengthens the neutral contract intentionally: an archived diagnostic
would classify such an inconsistent sample as having no forward update. An
admissible trace still matches the archived summary on the reference-derived
fixture in `scripts/tests/test_historical_travel_frontier.py`. Neither rule
proves shared lineage or repairs a source checkpoint. No V1 criterion changes.

### Consulter une demande précise d’admission

`bin/simumonde-historical-navigation admission-wait-status base FICHIER LIEU HABITANT`
lit un seul habitant (identifiant stable positif) dans un seul lieu du
checkpoint déjà publié. Le résultat JSON donne le tick, le temps courant et
les instants exacts du premier et du dernier contact. `request: null`
signifie seulement qu’aucune demande n’est présente dans ce checkpoint.
Une géométrie, un lieu ou un habitant inconnu est refusé. Cette lecture ne
prévoit pas une admission, ne récupère pas un reçu et ne rejoue aucun pas.

Le cas historique 187 est exécuté depuis l’archive v0.4.126 épinglée, puis
comparé dans une reprise native avec les géométries historiques. Le mouvement
conserve la demande accessoire avant de franchir sa marge et l’annule ensuite,
sans toucher à la demande du même habitant à sa destination ni à celle de
l’autre habitant. Les identifiants, temps, positions et horodatages des files
concordent après réouverture ; les lectures et refus ne réécrivent pas les
fichiers. Ce n’est ni une qualification du World complet ni un nouveau
critère V1.

## Build and verify a local candidate from a trusted checkout

On x86_64 Linux GNU, use a clean checkout at the exact trusted Git revision,
the pinned Rust toolchain (1.100.1) with its local Cargo cache, and Node.js 24
for the bundled journal replay check. Choose an output directory that does
not yet exist:

```sh
python3 scripts/build-native-historical-navigation-candidate.py \
  --expect-revision TRUSTED_FULL_COMMIT_SHA \
  --output /existing/parent/navigation-candidate
```

The build reads archived Git sources at that revision instead of untracked
files. It builds offline with only the navigation profile and checks that
the normal dependency graph contains just the core and agents crates.
The candidate contains a pinned navigation kit, its checksum and
`candidate.json`. The latter records an independently packaged and installed
local replay, including the read-only reproduction of prior results.
An existing destination is never replaced. Paths with spaces are supported.

This is a local candidate, not an authenticated distribution, a full World
import, or validation of any other operating system. The checksum is not a
signature. It does not include historical reference saves or domain modules.

### Advance once and retain both venue observations

For a reviewed East checkpoint at tick 0 and speed 1, use exactly two
rows with distinct venues, in the order you want in the retained report:

```sh
printf '1\tclinic\n3\tmarket-east\n' |
  ./bin/simumonde-historical-navigation frontier-pair-step east navigation.bin paired-run-first-0001 0 1
```

This changes the checkpoint: it advances exactly one scheduled tick
and atomically stores both observations with the command receipt. If
the acknowledgment is lost, repeat the same key, original tick,
speed, and ordered rows. When the receipt is retained, the command
returns the original report with `outcome: replayed` without advancing,
even after later changes. A different payload under that key is refused.
An evicted receipt is not a guarantee of replay; the original tick is
still required, so it cannot silently execute again after the clock
has advanced. Do not edit or reset a checkpoint to force a retry.

Use `observe-frontier` instead to read the current state without
committing anything. Both commands describe neutral movement and
admission only; the historic venue name does not imply a market
simulation or a health service, and an observation does not assert
that the selected resident attends that venue.
