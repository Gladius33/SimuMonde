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
