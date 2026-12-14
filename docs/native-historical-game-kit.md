# Essayer la préparation et la reprise d'un pas de jeu

Ce paquet Linux x86-64 est un candidat d'essai : l'exemple a été écrit
pour ce kit, sans archive historique privée. Il ne prouve ni le portage
complet du World v3 ni une capacité médicale.

Extraire le paquet dans un répertoire neuf et lancer depuis celui-ci :

```sh
sha256sum -c SHA256SUMS
bin/simumonde-historical-game-receive --plan samples/source.bin planned.bin samples/decisions.txt < samples/layout.txt
bin/simumonde-historical-game-receive planned.bin completed.bin < samples/layout.txt
cmp completed.bin samples/reference.bin
```

La commande de préparation écrit un nouveau plan et n'exécute pas le pas.
Un second processus reprend le plan et écrit le résultat. La seconde
commande annonce le tick 2 ; `cmp` réussit sans sortie lorsque le résultat
correspond exactement à l'exécution native ininterrompue. Réutiliser un nom
de destination existant est refusé. Aucun service externe n'est contacté.
