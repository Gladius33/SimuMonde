# File de service historique autonome, paquet Linux

Le paquet ne contient qu’un exécutable Rust, ce guide et un scénario de
jeu fictif. Il n’installe ni compilateur, ni navigateur, ni autre module.
Il ne sert pas au soin et ne lit pas les sauvegardes historiques du World.

Dans le dossier extrait, prenez deux noms de fichiers inutilisés :

```sh
./bin/simumonde-legacy-service-queue init partie.bin 3 28800 0
./bin/simumonde-legacy-service-queue preview-script partie.bin < samples/legacy-gameplay-service-demo.tsv
./bin/simumonde-legacy-service-queue fork-script partie.bin variante.bin < samples/legacy-gameplay-service-demo.tsv
./bin/simumonde-legacy-service-queue status partie.bin
```

La prévisualisation ne modifie aucun fichier. La branche écrit uniquement
`variante.bin`, qui doit être absent. Utilisez `run-script` seulement
pour appliquer la même suite au fichier de départ.

Le scénario enregistre d’abord deux arrivées sans distribuer de jeton.
Le passage suivant constate un départ et attribue le seul jeton au
slot restant. Le script complet est validé avant la sauvegarde. Conservez
le paquet avec une empreinte de confiance et utilisez le binaire sur le
système Linux et l’architecture auxquels il est destiné.
