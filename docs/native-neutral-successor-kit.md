# Neutral successor recipient kit

The kit contains the three independent Linux executables and the bounded
recipient scripts. It contains no archive, save, model or reference data.
Build with `scripts/package-native-neutral-successor.py` and independently
trusted SHA-256 values for the three exact executables used to create the
reviewed overlay. Keep the emitted kit digest separately from the tar.

A returned component is independently usable, not a fully restored World,
and the kit does not create a common live clock.

Verify the pinned tar with `scripts/install-native-neutral-successor.py
KIT.tar --sha256 TRUSTED_SHA256 --target x86_64-unknown-linux-gnu`.
Inspection writes nothing. Add `--destination NEW_DIRECTORY` to install
the checked files in a private, fresh directory. Do not share that working
directory with other writers. The verifier never executes an installed file.

Installation stages all verified files in a private sibling directory on
Linux. The receiver syncs their contents and publishes the entire completed
directory with a no-replace rename, then confirms the destination and syncs
its parent. It refuses to overwrite an existing destination, including one
created while installation was in progress. A system without the exclusive
rename primitive refuses rather than falling back to a replacing rename.
Before publication an abrupt interruption can leave a hidden staging
directory, not an installed kit. If publication happened but could not be
confirmed, exit **3** prints the expected kit digest and no success receipt.
Do not delete or overwrite the named destination based on that exit code.
Verify the delivered tar against its trusted pin and install again into a
different private destination if the state cannot be established. These
checks do not validate power-loss behavior of a specific filesystem.

Run the installed `scripts/receive-neutral-rng-successor.py` with the
original review and successor pins. When extracting one member, supply the
three installed binaries from `bin/` and the pin of the inspection output.
No repository, build tools or Node are required on the recipient PATH for
that frozen overlay/successor workflow. The binaries must match the reviewed
operator pins and be runnable on the receiving Linux system.

For a recipient without the repository, build with
`--recipient-installer setup.py` and deliver exactly the tar and that
separate installer. Obtain the two exact displayed digests independently
of the delivery. Compare both before running the installer, then run
`python3 -I setup.py KIT.tar --sha256 TRUSTED_KIT_SHA256 --target x86_64-unknown-linux-gnu`
for inspection (add `--destination NEW_DIRECTORY` to install). The
installer has no project imports and does not execute the kit. This
procedure does not authenticate a sender if both the package and its
supposed pins arrive through the same untrusted channel.

### Recevoir les trois composants après un seul rejeu

Dans la commande du receveur, remplacer la sélection individuelle par
`--component all` pour inspecter les trois empreintes et l’empreinte du
fichier tar déterministe. Après revue, reprendre les mêmes paramètres et
ajouter les trois opérateurs épinglés, une destination tar absente et
`--expect-inspection-sha256` calculé sur la sortie exacte de l’inspection.
L’archive est publiée sans écraser un fichier existant, seulement si le
rejeu depuis la genèse reproduit le successeur exact.

`RECEIPT.json` fixe la lignée, les trois noms, tailles et empreintes des
fichiers. Les trois fichiers restent des points de reprise indépendants
et peuvent être ouverts par leurs opérateurs respectifs. Le tar n’est
pas un état de monde intégré et ne synchronise pas une horloge en direct.

Pour inspecter ce tar sur un ordinateur qui ne possède ni archive
historique ni moteurs, utiliser :

```sh
python3 scripts/receive-neutral-rng-successor.py --inspect-carrier \
  checkpoints.tar --archive-sha256 "$CARRIER_SHA" \
  --expected-successor-sha256 "$SUCCESSOR_SHA"
```

Obtenir les deux empreintes du producteur par un canal de confiance ;
les recalculer depuis un fichier reçu ne prouve pas sa provenance.
Ajouter `--component navigation --destination navigation.bin` (ou
`admission` ou `rng-scenario`) pour remettre un membre à son opérateur.
Le mode hors ligne vérifie les bornes, le format canonique et toutes les
empreintes, mais ne rejoue pas la genèse. Pour établir la preuve de rejeu,
utiliser le mode producteur avec les trois opérateurs épinglés.

### Retour perdu après publication

Sous Linux, l'écriture d'un successeur ou d'un membre isolé ne confirme le
succès qu'après synchronisation du fichier et du répertoire de destination.
Si le nom final a été créé mais que la synchronisation ou le nettoyage
échoue, la commande sort avec le code **3**, sans reçu de succès. Le fichier
final peut déjà être présent : ne pas le supprimer ni relancer sur ce nom.
Avant une extraction, comparer les octets à l'empreinte attendue issue de
l'inspection vérifiée. Pour un successeur, vérifier son enveloppe et sa
lignée ; si le résultat exact n'avait pas pu être établi, reproduire la
genèse ou le plan épinglé vers un nouveau nom, puis comparer les octets.
Ce contrôle ne garantit pas la résistance à une panne matérielle, ni
l'exclusion d'écrivains tiers dans le répertoire de travail.

Pour vérifier une sortie déjà présente sans rien réécrire, remplacer
`--destination` par `--verify-existing FICHIER`. En mode `--inspect-carrier`,
préciser le composant : le fichier existant est comparé aux octets du membre
dans le tar épinglé. Depuis un successeur, préciser le composant (ou `all`)
et fournir l'empreinte de l'inspection exacte avec
`--expect-inspection-sha256`, sans passer d'exécutable au vérificateur.
Un succès signale `existing_output_matches: true`, jamais une nouvelle
publication ou une nouvelle preuve de rejeu. Une sortie absente, altérée,
accessible par lien symbolique ou provenant d'une autre revue n'est pas réconciliée.

### Rouvrir le tar sur le poste destinataire, sans rejouer

Le kit Linux v2 ajoute un contrôle natif des trois points de reprise en une
commande. Du côté destinataire, la seule donnée transférée requise est le
tar des checkpoints. L'archive historique, le plan initial et les outils de
compilation ne sont pas nécessaires. Le kit v1 reste installable, mais ne
contient pas cette commande.

```sh
python3 -I scripts/reopen-neutral-successor-carrier.py checkpoints.tar \
  --carrier-sha256 "$CARRIER_SHA" --successor-sha256 "$SUCCESSOR_SHA" \
  --navigation-bin bin/simumonde-historical-navigation --navigation-sha256 "$NAV_SHA" \
  --admission-bin bin/simumonde-admission-map --admission-sha256 "$ADMISSION_SHA" \
  --scenario-bin bin/simumonde-scenario --scenario-sha256 "$SCENARIO_SHA"
```

Utiliser les empreintes obtenues par un canal indépendant. Les trois lecteurs
ouvrent des copies temporaires, vérifient la géométrie, le catalogue et
l'horloge d'admission, ainsi que le reçu d'avancement du scénario RNG. La
sortie donne les positions natives séparément ; elle ne prétend pas que les
ticks ont la même unité ou valeur. Aucune avance, écriture persistante ou
publication. Si un lecteur refuse, aucun reçu partiel n'est émis. Ce contrôle
ne remplace ni la preuve du producteur ni une restauration du World complet.

### Faire avancer une copie reçue sans le producteur

Sur Linux, avec le kit v3 installé, utiliser
`scripts/fork-neutral-carrier.py` sur un tar reçu et épinglé à l'avance.
Les kits v1 et v2 existants restent installables sans cet outil.
Fournir le chemin du tar, les mêmes empreintes de tar et de successeur,
et les trois empreintes natives indiquées ci-dessus. Ne fournir aucun
binaire pour obtenir d'abord le plan JSON. Après revue, ajouter les trois
chemins de binaires et `--expect-plan-sha256`, calculé sur la sortie exacte
du plan, pour prévisualiser une avance locale sur copies temporaires.

Après revue de la prévisualisation exacte, ajouter `--publish NOUVEAU_FICHIER
--expect-preview-sha256 EMPREINTE`. Le nouveau fichier n'écrase rien et
contient les trois états natifs avancés ainsi que leurs preuves séparées.
Ce fichier de bifurcation locale est distinct du tar historique ; il ne
prolonge pas l'autorité du journal d'origine et ne restaure pas le World.
Pour ouvrir un état indépendamment, utiliser le même script avec
`--inspect-fork FICHIER --fork-sha256 EMPREINTE --extract rng-scenario
--destination NOUVEAU_CHECKPOINT` (ou `navigation` ou `admission`).


Si l’extraction a peut-être déjà eu lieu, remplacer `--destination` par
`--verify-existing FICHIER`. Le résultat compare le membre exact sans
rouvrir les opérateurs, relancer le pas ni écrire sur disque. Un fichier
différent, absent ou associé à un autre membre ne donne aucun reçu.

### Revue détachée depuis un export historique approuvé (kit v4)

Le kit v4 ajoute `scripts/review-frozen-neutral-cut.py` pour ouvrir un
export déjà gelé et deux projections Rust depuis l'installation seule.
Il n'embarque ni outil de capture du writer historique, ni archive de
référence, ni sauvegarde cliente. Les kits v1–v3 restent vérifiables ;
seul v4 contient cette entrée. Le contrôle `--help` ne vérifie aucun état.

À partir du préfixe installé, indiquer le JSON exporté, le plan canonique
précédant sa publication et son empreinte obtenue indépendamment :

```sh
python3 -I scripts/review-frozen-neutral-cut.py GELE.json \
  --export-plan PLAN.json --expect-export-plan-sha256 SHA_PLAN \
  --navigation-bin bin/simumonde-historical-navigation --navigation-sha256 SHA_NAV \
  --admission-bin bin/simumonde-admission-map --admission-sha256 SHA_ADMISSION \
  --ttl-seconds 30
```

Le parcours avec publication approuvée, réconciliation sans réécriture et
réception des deux composants est décrit dans
[Reprise du point historique](native-compaction-crash-gap.md#reprendre-deux-membres-rust-sans-lancien-producteur).
L'installation fournit les programmes locaux ; elle ne certifie ni la
provenance des empreintes reçues ni la reconstruction de tout le World.

### Ajouter le tirage indépendant au point gelé

Avec un résultat de revue du point gelé approuvé séparément, utiliser
`scripts/extend-neutral-cut-rng.py check GELE.json PAIRE`. En plus des
empreintes de la source, de la paire, de sa revue native et de l’exécutable
scénario, fournir les deux documents d’approbation :

- `--frozen-export-plan PLAN.json --expect-frozen-export-plan-sha256 SHA_PLAN` ;
- `--frozen-review REVUE.json --expect-frozen-review-sha256 SHA_REVUE`.

Le plan de continuation associe ces approbations à la même paire et aux
mêmes octets v3. La commande `publish` utilise le même ensemble, plus
`--scenario-bin`, l’empreinte indépendante du plan de continuation via
`--expect-overlay-plan-sha256` et un chemin de destination neuf. Après
publication, `receive` peut ouvrir la paire ou le scénario RNG sans
le programme historique ni les documents de l’export. Le scénario reprend
le générateur indépendamment ; il ne synchronise pas une horloge du monde
et ne rejoue pas le journal. Ce chemin d’approbation est optionnel et les
anciennes continuations restent lisibles.

Après perte du retour de réception, remplacer la destination de
`receive` par `--verify-existing FICHIER`. Le contrôle compare les octets
au membre de la continuation épinglée, sans exécuter de programme natif ni
modifier le fichier. Une copie absente, modifiée ou redirigée est refusée.
Ce succès prouve la correspondance des octets, pas une nouvelle reprise.

Le kit peut également avancer ces trois états sur la base de l'enveloppe
seule, avec `continue-neutral-rng-cut.py` et les empreintes exactes de
l'enveloppe, de sa revue et des opérateurs. Faire d'abord établir le plan,
puis fournir son empreinte et les trois exécutables pour publier un
successeur neuf. Cela ne restaure pas l'autorité du journal historique.

For the three-member continuation, exit 3 reports the **final generation**
and the expected successor SHA-256 if linking the exact bytes succeeded
but publication was not confirmed. No success JSON is emitted. Retain the
destination; compare its hash before passing it as the pinned parent to
the read-only successor inspector. A batch reports only the final
destination, never an intermediate generation as published. A matching
hash is an exact-byte check, not a new replay or proof of crash durability.

To check an ambiguous three-member write, run the installed continuation
script with the same pinned overlay, review, operator hashes and elapsed
policy, adding `--verify-existing --parent SUCCESSOR --parent-sha256 SHA256
--expect-generation N`. Do not pass an output or executables. This compares
the exact whole file, validates its envelope and reports the three member
hashes. It neither replays the operation nor proves all earlier generations.

### Interrupted packaging

The producer checks the optional installer and the archive destinations
before writing either file. Each complete file is staged privately, flushed,
and published exclusively; on Linux the parent directory is synchronized.
If the optional second write fails after the first was linked, the producer
returns exit code 3 and the expected SHA-256 values rather than deleting the
first file. Code 3 means the pair was not fully confirmed, not that any final
file is invalid or absent. Compare any existing byte hashes before using them.
Do not retry over an existing destination; if a new pair is needed, use two
new names. This is not an atomic two-file transaction.
