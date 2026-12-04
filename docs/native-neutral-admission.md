# Admission indépendante, site rectangulaire

Le binaire utilise la géométrie et la file FIFO du moteur existant, sans
économie, P01, serveur, réseau ni navigateur. Il ne lit pas le World
historique. Construire seulement le profil navigation :

```sh
cargo build --locked --offline -p simumonde-agents --no-default-features --features navigation --bin simumonde-admission-venue
```

`seed NEW_FILE` lit une projection explicite de 256 Kio au maximum.
La première ligne est `SM-NEUTRAL-ADMISSION-V1`. Une ligne `venue`
contient x, y, largeur, hauteur, limite configurée, limite active et
temps. Ensuite, les lignes `resident` contiennent slot, x et y, dans
l’ordre consécutif à partir de zéro ; les lignes `wait` contiennent
slot, première et dernière demande, dans l’ordre réel d’arrivée.
Champs séparés par des tabulations. Maximum 4 096 emplacements.

`status FILE` rouvre sans écrire. `set-limit FILE LIMIT|reset` modifie
seulement la limite et la file ; fermer n’évacue pas les présents.
`attempt FILE SLOT X Y TIME` enregistre atomiquement une traversée ou une
attente, à temps non décroissant. Les demandes ne passent pas devant la
tête de file. Le checkpoint CRC ne prétend pas authentifier les données
ni fonctionner avec plusieurs écrivains ; utilisez un dossier privé.

Le test compare 11 observations archivées (cas 168 et 173) : capacité
nulle, départ autorisé sans réadmission, ordre conservé jusqu’à fermeture,
et rejet de limites invalides. Une fermeture d’un site indépendant ne
touche pas la sauvegarde suivie. Les positions et la géométrie sont une
projection volontairement limitée ; la comparaison ne prouve pas la
restauration du World ni d’un autre quartier.

`scripts/export-legacy-neutral-admission.py` accepte une copie v3 nue
vérifiée par une empreinte de confiance ou une capture v3 explicitement
vérifiée. La géométrie doit être
explicitement déclarée `v0.4.126-base`. Les étiquettes historiques
`market` et `clinic` ne désignent que deux rectangles fixes. Les autres
files, surcharges de capacité hors du site sélectionné et les reçus
sont refusés ; aucun
World complet, traitement, paiement ou autre routine n’est importé.

Sous Linux, la commande suivante vérifie aussi le binaire avant de
publier le nouveau checkpoint, puis le relit dans un dossier privé :

```sh
python3 scripts/migrate-pinned-legacy-neutral-admission.py WORLD.json NEW_FILE   --known-layout v0.4.126-base --place market --source-sha256 TRUSTED_SOURCE_SHA256   --native-bin ./simumonde-admission-venue --native-sha256 TRUSTED_NATIVE_SHA256
```

La source reste intacte ; la destination est créée exclusivement. Les
empreintes fournies ne prouvent pas l’identité de leur fournisseur.

`cancel FILE SLOT TIME` retire seulement la demande de ce slot, sans
déplacer ni évacuer un résident. `prune FILE TIME TTL` retire les
demandes dont le dernier contact date de **strictement plus** de TTL
secondes ; à l’égalité exacte, la place reste réservée dans la file.
Les commandes rouvrent et publient l’état validé en un seul passage.
Le cas archivé 172 vérifie le parcours complet attendu (annulation,
expiration, départ puis admission, sans file quand la capacité est
nulle) ; la comparaison au cas 175 ne couvre que la frontière
d’expiration, pas l’index multi-sites du World.


Pour une capture avec journal, remplacer `--source-sha256` par
`--legacy-journal WORLD.json.journal --capture-pins TRUSTED_PINS.json`.
En présence d’une intention de compaction, ajouter explicitement
`--legacy-compaction-intent WORLD.json.compact` et, si le nouveau
checkpoint a déjà été publié, `--legacy-compaction-predecessor OLD.json`.
Utiliser `audit-legacy-capture.py` pour contrôler en lecture seule un
jeu d’octets gelé et comparer à une copie matérialisée de référence.
Ne pas valider une capture inattendue en recalculant ses empreintes.
Un journal effacé ou incomplet, une preuve changée ou une autre file
refusent la publication native ; le dossier historique n’est pas réparé.

Le cas 176 est exercé avec trois interruptions réelles de la référence :
journal synchronisé, intention synchronisée, checkpoint synchronisé.
Pour le rectangle sélectionné seulement, les octets natifs sont
identiques à ceux issus de la copie nue contrôlée. La file conserve
l’ordre, la dernière demande et la priorité après départ d’un occupant.
