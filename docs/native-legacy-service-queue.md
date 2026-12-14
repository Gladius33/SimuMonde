# Rejouer la file de service du jeu historique

Le binaire isolé utilise la règle de file déjà présente dans le jeu, avec
des scores et des jetons fictifs. Il n’interprète aucune mesure médicale,
n’embarque ni clinique réelle, ni P01, ni population, économie, réseau
ou navigateur. Les candidats et les jetons disponibles sont fournis à
chaque frame ; ils ne sont ni fabriqués ni mémorisés par la file.

```sh
cargo build --locked --offline -p simumonde-agents --no-default-features \
  --features legacy-service-queue --bin simumonde-legacy-service-queue
target/debug/simumonde-legacy-service-queue init file.bin 3 28800 0
printf '0\t40\n1\t40\n' | target/debug/simumonde-legacy-service-queue advance file.bin 28800 0 0
target/debug/simumonde-legacy-service-queue status file.bin
printf '1\t40\n' | target/debug/simumonde-legacy-service-queue advance file.bin 28805 0 1
```

La commande attend **tous** les candidats actuellement éligibles, y
compris ceux qui attendent déjà. Une ligne contient un identifiant
de slot, une tabulation et un score fictif du jeu. L’entrée est bornée
à 64 Kio et 4 096 emplacements. L’absence d’un ancien candidat quitte
la file une seule fois. À temps égal aucun jeton n’est servi, mais la
liste d’attente peut changer. Le résultat indique le solde de jetons
**de cette frame**, les slots servis et les durées mesurées.

Le checkpoint CRC natif `SMCLQ001` conserve le temps, le numéro de
passage, la capacité et les instants d’arrivée, en ordre canonique
par slot. Un chemin réservé au stockage intermédiaire, une enveloppe
étrangère, des reçus, une liste dupliquée ou un retour d’horloge ne
remplacent pas la publication. Le dossier doit rester privé et un seul
écrivain doit opérer ; aucune promesse après coupure de courant.

Le test de processus compare neuf lignes à l’archive v0.4.126 épinglée :
départ et abandon compté une seule fois, tranche fractionnaire avec
reprise sans remise à zéro, et ordre exact lors d’un service après
attente. Le comparateur historique général du cas 261 utilise un marché ;
la mesure de cette file isolée ne prouve ni sa parité, ni celle du World.

`migrate-wait NEW_FILE` accepte une projection ASCII explicite sur stdin,
bornée à 160 Kio. Première ligne `SM-LEGACY-GAME-QUEUE-V1`, deuxième ligne
capacité, temps, numéro de passage ; les lignes suivantes donnent slot et
heure d’arrivée, en ordre strictement croissant par slot. Les champs sont
séparés par des tabulations. Le programme n’ouvre pas le JSON original et
ne remplace pas un fichier existant. Toute ligne invalide empêche la
création. Cette projection ne constitue pas un état complet du World.

Pour partir d’une sauvegarde v3 de confiance, l’exporteur facultatif lit
la copie gelée, sans modifier la source ni montrer son empreinte :

```sh
set -o pipefail
python3 scripts/export-legacy-game-queue.py WORLD.json --require-base-sha256 TRUSTED_SHA256   | target/debug/simumonde-legacy-service-queue migrate-wait NEW_FILE
```

L’empreinte doit avoir été obtenue séparément et vérifiée par le
destinataire. Un journal, un compactage en attente, des reçus, une entrée
de file étrangère (dont le marché) ou une date incohérente refusent
l’export total. Une ancienne v3 où la colonne manque restaure la file
vide, conformément au lecteur d’archive. La projection ne conserve ni
les stocks, ni la population, ni les autres services. Un test local
réouvre une vraie sauvegarde v3 de l’archive, exporte deux temps
d’attente, puis constate que le prochain service sélectionne le même
slot que le jeu historique.

`run-script FILE` lit un scénario de frames explicites et ne publie
qu’après leur acceptation complète. Le fichier fourni à stdin commence
par `SM-LEGACY-GAME-QUEUE-SCRIPT-V1`. Une ligne `frame` contient
temps, numéro de passage et jetons, suivie de zéro ou plusieurs lignes
`candidate` contenant slot puis score fictif. Champs séparés par des
tabulations ; 128 frames, 32 768 candidats et 768 Kio au total au
maximum. Une frame invalide même en fin de script ne publie rien,
ni fichier modifié ni résultats partiels. Les index de résultats sont
relatifs au script, à partir de zéro, et non au checkpoint.

Le scénario archivé 270 a aussi été rejoué entièrement : 41 observations
dont la file initiale, 120 passages servis, puis dix étapes sans service.
Le Rust compare chaque ordre et état intermédiaire, et les mêmes octets
finaux entre un script entier, une reprise au passage 16 et des commandes
séparées. Les candidats et jetons viennent de valeurs observées dans
l’ancien jeu ; cela ne vérifie pas les décisions complètes de celui-ci.

Le paquet de test se construit avec `scripts/package-native-legacy-service-queue.py`
à partir du binaire de profil isolé. Le vérificateur de paquet reconstruit
l’archive à l’identique, la vérifie et lance l’exécutable réellement extrait
pour une reprise valide et un refus tardif sans modification.

Une nouvelle projection `SM-LEGACY-GAME-QUEUE-V2` ajoute le nombre exact
de lignes d’attente au quatrième champ de la deuxième ligne. Si même une
ligne entière manque à la fin, le programme refuse de créer le fichier.
L’ancienne V1 reste lisible pour les projections déjà produites, mais ne
peut pas distinguer une file plus courte d’une copie tronquée en fin de ligne.

`export-legacy-game-queue.py --include-count` produit le format V2.
La commande conseillée sous Linux vérifie les empreintes **du v3 et du
binaire** et garde la projection comptée en mémoire, sans pipeline :

```sh
python3 scripts/migrate-pinned-legacy-game-queue.py WORLD.json NEW_FILE   --source-sha256 TRUSTED_SOURCE_SHA256   --native-bin ./bin/simumonde-legacy-service-queue   --native-sha256 TRUSTED_NATIVE_SHA256
```

Elle exécute une copie privée des octets du binaire vérifié, relit
le résultat avant de publier, puis crée exclusivement la destination.
Le dossier de publication doit être privé, sur un système qui accepte
les liens physiques. Un refus ne supprime ni n’écrase jamais un fichier
existant. Les empreintes de confiance sont des entrées, pas une preuve
d’identité du fournisseur. Cette opération transporte uniquement la
file de jeu explicitement reconnue ; elle n’ouvre pas d’autres services.

Une capture vérifiée d’une base v3 et de son journal frère gelés est aussi
acceptée. Auditez d’abord la paire avec `--audit-legacy-journal` et
`--emit-audit-pins`, puis conservez **seulement** l’objet `pins` dans un
fichier privé de confiance. Pour la migration de cette paire remplacez
`--source-sha256` par `--legacy-journal BASE.journal --capture-pins PINS.json`.
Le binaire et son empreinte restent obligatoires. L’exporteur seul emploie
`--legacy-journal BASE.journal --require-capture-pins PINS.json`.

Une compaction en attente est refusée par défaut. Une retouche du
journal même sans effet sur son résultat est refusée par son empreinte.
Le cas testé arrête le vrai écrivain archivé au point `journal-synced`,
puis compare la création et la reprise native à la copie matérialisée
séparément. C’est une migration contrôlée de la seule file de jeu,
pas une réparation du serveur d’origine ni une garantie de durabilité.

Pour migrer une interruption de compaction **explicitement vérifiée**,
ajoutez `--legacy-compaction-intent BASE.compact` à l’audit et à la
migration. Si le nouveau fichier a déjà été publié, fournissez aussi
`--legacy-compaction-predecessor OLD.json`, la copie exacte de l’ancien
fichier. Le marqueur de verrou original et le journal complet doivent
être conservés. Une fois le journal vidé, il manque une preuve : ce
chemin refuse le dossier au lieu de choisir un état. Ces vérifications
ne reprennent ni ne modifient l’ancien serveur.

`python3 scripts/audit-legacy-capture.py BASE --legacy-journal BASE.journal`
vérifie la capture sans charger l’outil d’économie. Ajoutez
`--expect-materialized FICHIER` pour comparer une copie indépendante,
ou `--emit-audit-pins` pour conserver des empreintes privées. Le mode
`--classify-legacy-source` observe la forme sans rejouer. L’audit
n’exécute aucun scénario et ne déduit aucune autorité d’un chemin.

### Examiner une alternative sans écraser la file

`preview-script FILE` exécute les mêmes frames dans une copie mémoire et
préfixe exactement les résultats par `publication<TAB>preview-only`.
`fork-script FILE NEW_FILE` produit les mêmes résultats mais écrit le
nouveau point de reprise, sans toucher à `FILE` ni remplacer une
destination existante. Une frame invalide ne donne aucun résultat partiel
et ne crée aucun fichier. Les deux opérations lisent une seule version
publiée d’une file de jeu isolée ; elles ne réservent pas le fichier
source et ne prétendent pas reproduire une simulation de soins.

`compare-supply FILE LEFT_SCRIPT RIGHT_SCRIPT` compare deux calendriers
de ressources depuis la même file publiée, lue une seule fois.
Les deux scripts doivent porter exactement les mêmes dates, ticks et
candidats dans le même ordre. Seule la dotation peut varier. Le rapport
distingue les deux trajectoires, y compris les files d'attente finales ;
il ne modifie aucun fichier. Une entrée non comparable ou une frame
tardive refusée ne produit aucun résultat, même pour l'autre alternative.

Les écritures `advance` et `run-script` prennent le même verrou coopératif
du répertoire avant de lire l'état à modifier. Si un autre processus le
détient, la commande échoue sans écrire ni produire de résultat.
Les lectures d'état et comparaisons restent possibles. Le verrou vide
reste dans le répertoire ; ne pas le supprimer pendant une opération.
Ce mécanisme protège les processus qui le respectent sur un système local,
pas les modifications externes ni la durabilité après perte de courant.
