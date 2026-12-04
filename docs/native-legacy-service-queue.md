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
