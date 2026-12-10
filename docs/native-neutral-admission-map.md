# Admission native : plusieurs lieux neutres

Le profil Rust `navigation` expose `simumonde-admission-map`. Il ne
charge aucune règle économique ni médicale et ne lance ni serveur,
ni navigateur. Il conserve une seule position par résident et utilise
le même moteur FIFO et le même index inverse que le backend existant.

```sh
cargo build --locked --offline -p simumonde-agents --no-default-features \
  --features navigation --bin simumonde-admission-map
target/debug/simumonde-admission-map seed admissions.bin < projection.tsv
target/debug/simumonde-admission-map status admissions.bin
```

Format TSV d'entrée : première ligne `SM-NEUTRAL-ADMISSION-MAP-V1`,
puis `time TAB temps`, ensuite `place TAB id TAB x TAB y TAB largeur
TAB hauteur TAB limite-configurée TAB limite-active`, `resident TAB
slot TAB x TAB y` et enfin `wait TAB place TAB slot TAB premier-contact
TAB dernier-contact`. Les IDs de lieu et de résident commencent à zéro
et doivent être consécutifs ; les lignes d'attente sont regroupées par
lieu dans leur ordre d'arrivée. Limites : 16 lieux, 4 096 résidents,
2 Mio de texte, coordonnées et temps bornés. Aucun format historique
n'est accepté directement.

Exemple de projection minimale (deux lieux, un résident déjà présent
dans chacun, un troisième peut tenter le second) :

```text
SM-NEUTRAL-ADMISSION-MAP-V1
time	0
place	0	10	10	10	10	1	1
place	1	40	10	10	10	1	1
resident	0	15	15
resident	1	45	15
resident	2	30	15
```

`attempt FILE SLOT X Y TIME` peut traverser plusieurs rectangles.
Si la traversée est refusée, rien ne bouge, mais les demandes bloquées
sont ajoutées aux files concernées, sauf si leur capacité est nulle.
`set-limit FILE PLACE LIMIT|reset`
ferme ou modifie un seul lieu ; fermer annule sa file sans évacuer.
`cancel FILE SLOT TIME` retire toutes les attentes du résident.
`prune FILE TIME TTL` retire les demandes dont le dernier contact
date de strictement plus de TTL secondes.

Le checkpoint CRC `SMADMM01` publie tout l'état du plan en une fois ;
un checkpoint d'un autre profil ou avec reçus est refusé. Ce n'est
ni une signature ni une garantie contre les coupures d'alimentation.
Utiliser un dossier local privé et un seul opérateur écrivain.

Le test du cas historique 175 compare les deux lieux, l'expiration
à la frontière, la reconstruction des files, la fermeture sans
évacuation et la dernière admission. Le test Rust d'index vérifie
également un même résident qui attend dans plusieurs lieux. Le
checkpoint n'est pas un format World général.

Avec l'archive privée épinglée et Node.js 24, la référence numérique se
reproduit sans exporter la source historique :

```sh
python3 scripts/generate-legacy-neutral-admission-map-fixture.py /chemin/prive/reference.zip \
  | cmp - fixtures/legacy-neutral-admission-case-175-v0.4.126.tsv
```

Pour une source historique v3 approuvée, le
[kit Linux d'admission](native-neutral-admission-migration-bundle.md#two-venue-map-variant)
produit ce checkpoint à partir de deux rectangles de la variante base.
Il ne s'agit pas d'une migration générale : l'audit exige des preuves
du journal et n'abandonne pas silencieusement les files hors périmètre.

## Contrôler et copier sans changer l'autorité

- `recovery-check FILE STAGE` examine le checkpoint publié et un
  fichier intermédiaire explicitement nommé dans le même dossier privé.
  Il distingue état accepté, état étranger dans une enveloppe valide,
  enveloppe incomplète ou fichier absent. Il ne recherche pas de candidat,
  ne publie rien et ne promeut rien, même si le fichier publié manque.
- `backup FILE DESTINATION` vérifie le type natif puis copie les octets
  validés vers un nom neuf. La source n'est jamais réencodée ni avancée.
- `compare LEFT RIGHT` valide les deux sources et signale l'égalité en
  octets, sans déduire une provenance des empreintes ou du CRC.

Le parcours d'acceptation crée un intermédiaire incomplet, un état
complet sans publication et un état étranger mais correctement
encapsulé. Il vérifie qu'aucun ne remplace la publication et qu'une
copie évolue indépendamment après réouverture. Ce n'est pas une
qualification de récupération après coupure de courant.

## Faire expirer les demandes à l'horloge du socle

Copier un plan natif non horodaté par un ordonnanceur dans une
publication qui contient **dans le même fichier** l'horloge et
les deux ou plusieurs files :

```sh
simumonde-admission-map clock-seed admissions.bin admissions-clocked.bin 3600
simumonde-admission-map clock-status admissions-clocked.bin
simumonde-admission-map clock-advance admissions-clocked.bin attente-phase-0001 0 1000 running
```

Le plan initial reste intact. Le nouveau fichier exige un temps initial
entier en secondes et un état de module encodable en 256 Kio. Le TTL
explicite est compris entre 0 et 86 400 secondes. Le pas est d'une seconde,
le rattrapage est limité à deux pas par commande et l'intervalle fourni
par l'appelant va de 0 à 4 000 ms. La publication valide que le nombre
de pas de la phase concorde avec le compteur de l'horloge centrale.
Le mode `paused` ne fait pas expirer les demandes et garde la dette
déjà accumulée. Une demande à la seconde exacte du TTL reste en file.
Une clé retenue répond avec son reçu initial sans reproduire les pas ;
une clé retenue avec des arguments différents est refusée.

C'est une tranche de composition Rust neutre, limitée à l'expiration
des files et à leur reprise conjointe. Elle ne modélise pas un World,
ne rejoue pas le temps mural et n'exécute pas de déplacement dans cette
phase. Le checkpoint d'horloge est volontairement distinct du plan
natif que les commandes ordinaires de déplacement savent modifier.

Sur ce type de checkpoint, `clock-recovery-check FILE STAGE` examine
une publication et un intermédiaire explicites et refuse un plan
sans horloge ou un état dont le compteur du socle et celui du plan
ne concordent pas. Le contrôle ne promeut jamais le candidat.
`clock-backup FILE DEST` vérifie le même contrat avant de copier
à l'octet vers un nom neuf, et conserve les reçus de la simulation.
Le kit Linux extrait réexécute ce parcours depuis la migration
de deux lieux : deux frontières TTL distinctes, copie autonome et
absence de promotion d'un intermédiaire valide.

## Observer une attente sans avancer la simulation

`report FILE THRESHOLD` décrit chaque lieu au temps déjà publié.
Pour un fichier conjoint, utiliser `clock-report FILE THRESHOLD` :
l'horloge n'avance pas et le résultat est calculé sur son état validé.
Chaque ligne `waiting` contient : lieu, nombre de demandes, ancienneté
maximale, ancienneté moyenne, nombre au seuil ou au-delà, places
disponibles. L'ancienneté part du premier contact ; l'expiration
utilise le dernier contact et une inégalité stricte.

`age FILE PLACE SLOT` donne l'âge d'une demande dans un plan natif
ordinaire. `absent` se distingue explicitement d'une demande de zéro
seconde. Un identifiant ou un seuil hors limites est refusé. Aucune
de ces opérations ne met à jour le temps, ne renouvelle la file et ne
modifie le fichier, même si une attente a dépassé le seuil.

Le cas historique 182 est confronté au vrai v3 piné avec une demande
de 100 secondes et un seuil de 50 : le moteur archivé et le plan natif
rouvert observent une demande, 100 secondes d'ancienneté maximale
et moyenne, une demande au seuil et zéro place disponible. Le test
contrôle que les octets source et natifs ne changent pas en observant.
Le kit Linux extrait vérifie aussi le rapport après une expiration
sur le checkpoint conjoint.

`clock-preview FILE KEY REV ELAPSED_MS running|paused` applique en
mémoire les mêmes étapes que `clock-advance`. Le résultat est une
prévision, jamais une écriture ni une réservation de clé. Le reçu
prévu et l'état final concordent avec la commande réelle si aucun
autre écrivain n'intervient. Pour une clé encore retenue, le reçu
peut être plus ancien que l'état publié présenté ; un argument
différent avec la même clé est refusé. Ne jamais traiter la prévision
comme une confirmation de publication.

### Read the published map catalogue

`simumonde-admission-map catalogue FILE` emits numeric place IDs,
rectangle coordinates, default limits and effective limits as
`SM-NEUTRAL-PLACE-CATALOGUE-V1` TSV. `clock-catalogue FILE` reads the
same rows at one published clocked revision and identifies that revision.
A zero effective limit means the place is closed to new admission, not
that its geometry or existing residents were deleted.

The catalogue never returns resident positions or waiting entries. Reading
does not advance the clock, consume receipts, expire a queue or rewrite either
kind of checkpoint. The place IDs are the fixed numeric positions from the
neutral seed; this is not the historical named World catalogue or its HTTP
contract.

### Review and apply a multi-place capacity change

Make a verified copy with `backup LIVE REFERENCE`, retain that exact copy,
and pipe the same bounded TSV into `preview-limits REFERENCE` and
`apply-limits LIVE REFERENCE`:

```text
SM-NEUTRAL-LIMIT-PLAN-V1
0<TAB>0
1<TAB>reset
```

Replace `<TAB>` with a literal tab. One to sixteen distinct numeric place
IDs are allowed; a numeric limit or `reset` is required. Preview gives the
prospective catalogue and writes nothing. Apply refuses if the whole live
publication differs even when the visible geometry and limits still agree.
It changes all listed limits together or none. It does not reserve changes
at preview time, delete residents, alter a clocked map, or accept a stale
reference implicitly.

### Reconcile clock receipts without retrying commands

Pipe a bounded TSV document into `clock-receipts FILE` to check one to
32 exact earlier commands against a single committed clock and map.
Use header `SM-NEUTRAL-CLOCK-RECEIPT-QUERY-V1`, then one LF-terminated row
per query: `KEY<TAB>EXPECTED_REV<TAB>ELAPSED_MS<TAB>running|paused`.
The original expected revision is part of the command identity.

The response records the observed publication revision and tick count,
then each row index and `matched`, `conflict`, or `unknown-or-evicted`.
A matched row includes the original receipt revision, ticks and batch
size; those can be older than the snapshot. No key is echoed, no query
reserves anything, and malformed input or a foreign checkpoint yields
no report. A missing receipt is not evidence that the command never ran.

### Compare two clocked publications

`clock-compare LEFT RIGHT` verifies two previously saved clocked plans and
reports saved-byte identity separately from execution-state identity.
The execution comparison uses the clock frontier and exact map section;
different receipt histories may produce the same execution state.
Clock diagnostics, visible catalogue, and expiration TTL are reported
separately. A matching catalogue alone does not establish a matching
queue, clock or saved state. Neither plan is modified or advanced.
The reads are sequential, not a simultaneous snapshot of two live files;
use frozen references when comparing active and archived work.

### Frozen geometry registry with unmetered locations

The CLI can publish a separate registry and then read it beside a native
map. `registry-create MAP NEW-REGISTRY` consumes a bounded ASCII document
from stdin. Start with `SM-NEUTRAL-PLACE-REGISTRY-V1`, then write a
tab-separated `bounds WIDTH HEIGHT` line and `place` lines in increasing
identifier order. After the identifier and kind, specify integer
`X Y WIDTH HEIGHT`, then either `unmetered` or `metered SLOT DEFAULT_LIMIT`.
The registry must bind every admitted slot exactly once with the same
geometry and default limit. A new registry never replaces an existing
file.

`registry-catalogue REGISTRY MAP [KIND]` checks the complete binding before
emitting any rows, including when a kind filter is selected. The row
identifiers and kinds come from the frozen registry, not per-request
aliases. The last column is the current limit from the map, or literal
`none` for an unmetered place. A closed gate with capacity `0` is not an
unmetered place. Neither file changes on a read. This command opens one
committed snapshot of each input; it does not provide a joint transaction
for two writers or restore the historical HTTP application.

### Composer les déclarations de deux fournisseurs de lieux

```sh
simumonde-admission-map registry-compose MAP NOUVEAU_REGISTRE FRAGMENT_A FRAGMENT_B
simumonde-admission-map registry-catalogue NOUVEAU_REGISTRE MAP access
```

Chaque fragment est un fichier texte local au format
`SM-NEUTRAL-PLACE-REGISTRY-V1`. Les fragments déclarent les mêmes bornes, mais
des identifiants et emplacements de jauge distincts. Le registre conserve
l'ordre canonique quel que soit l'ordre des fichiers. Les géométries et limites
par défaut doivent correspondre à tous les emplacements du fichier `MAP`.
L'opération ne modifie aucun fichier d'entrée et refuse d'écraser la destination.
Un emplacement sans jauge reste distinct d'un emplacement fermé.

### Observer le registre à une révision d'horloge précise

```sh
simumonde-admission-map clock-registry-catalogue REGISTRE CARTE_HORLOGE REVISION access
```

La commande relit un seul état commis, vérifie tous les liens du registre
avant l'application du filtre, puis indique la révision et le nombre de pas
de simulation. Une révision obsolète ou future est refusée sans résultat.
La révision et le nombre de pas peuvent différer après une pause. La
commande ne réserve, n'avance et ne rejoue aucune opération, et fonctionne
également à partir d'une copie de sauvegarde cohérente. Il ne s'agit pas de
l'ancien service HTTP ni d'une garantie qu'aucun écrivain ne publiera une
nouvelle révision après la lecture.

### Mettre de côté la géométrie et l'horloge ensemble

```sh
simumonde-admission-map registry-backup REGISTRE CARTE_HORLOGE REVISION NOUVEAU_PAQUET
simumonde-admission-map bundle-catalogue PAQUET
simumonde-admission-map bundle-restore-clock PAQUET NOUVELLE_CARTE_HORLOGE
```

La création refuse les révisions périmées ou futures, les registres incompatibles
avec la carte et les destinations existantes. Le paquet conserve les octets
de la carte commise et ses reçus. On peut consulter le catalogue directement
dans le paquet et restaurer l'horloge à l'identique, sans fichiers sources.
La restauration ne crée que l'horloge, et ne restaure ni un monde historique
complet ni un service HTTP. Le contrôle d'intégrité détecte la corruption
accidentelle, pas l'identité de l'auteur. Utiliser un répertoire privé et un
système de fichiers local ; aucune garantie de survie à une coupure secteur.

### Consommer le catalogue de la sauvegarde par une API locale

```sh
simumonde-admission-map bundle-catalogue-json PAQUET
simumonde-admission-map bundle-catalogue-http PAQUET 0
```

La commande HTTP affiche l'adresse locale choisie, puis expose seulement
`GET /api/v1/places`. Elle sert le catalogue de ce paquet immuable et sa
révision : elle ne suit pas une horloge en écriture. Elle n'ouvre aucun
accès distant et ne livre ni reçu, ni file d'attente, ni donnée métier.
Le JSON conserve notamment `capacity: null` pour une place sans jauge et
`capacity: 0` pour une place fermée. Il ne restitue pas les libellés
d'affichage anciens ni l'API historique complète.

### Modifier un plafond sans avancer l’horloge

`clock-limit FILE KEY REV PLACE LIMIT` modifie un seul lieu dans le
checkpoint couplé. Le plafond zéro vide cette file sans déplacer les
occupants, sans avancer le temps et sans effacer la dette de l’horloge.
`reset` rétablit le plafond par défaut sans recréer la file vidée.
Le reçu et l’état sont publiés ensemble. Rejouer la même clé, avec la
même révision et les mêmes arguments, rend le résultat initial sans
refermer le lieu. Le reçu indique uniquement sa révision et son tick ;
relire `clock-status` pour voir l’état actuel. Une version antérieure
peut refuser un checkpoint contenant ces nouveaux reçus.

`clock-cancel FILE KEY REV SLOT` retire, au même instant, les demandes
d’un seul résident de toutes les files, sans modifier les autres demandes.
Les commandes `clock-cancel-receipt` et `clock-limit-receipt` prennent
exactement les arguments d’origine et lisent la publication sans entrer
dans le chemin d’exécution. Elles distinguent un reçu correspondant,
une clé utilisée avec d’autres arguments et un résultat inconnu ou évincé.
Un reçu confirme la révision et le tick d’origine, pas l’état actuel des files.

`clock-attempt FILE KEY REV SLOT X Y` tente un déplacement au temps
commis. La destination est donnée en unités de la carte, sur la grille
exacte de 1/8 (par exemple `15.125`), sans arrondi implicite. Si le
franchissement est refusé, la demande rejoint la file et le résident ne
bouge pas. Le reçu certifie que la tentative a été enregistrée, pas que
le passage a réussi ; relire `clock-status` pour voir la position et la
file. `clock-attempt-receipt` vérifie les arguments d’origine sans retenter.
