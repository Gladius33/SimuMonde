# Cas historique 38 : annulation après une mutation partielle

Le test d’origine force une erreur **après** la mutation du World, pendant
une requête authentifiée. Il exige le retour à l’état initial et la réussite
de la relance avec la même clé. Pour reproduire cette preuve locale, exécuter :

```sh
python3 scripts/verify-archived-receipts-case38.py \
  --archive /chemin/de/confiance/SimuMonde-v0.4.126.zip
```

Le vérificateur n’exécute que l’archive privée dont le SHA-256 est épinglé,
avec Node.js 24 et une écoute limitée à la boucle locale. Il lance le test
d’origine, puis compare une projection de quatre assertions au test Rust
natif : mutation suivie d’une erreur, état restauré, même clé utilisable
et résultat de la relance égal à 7. La projection SHA-256 est
`772ef7f09380f7ea6a3bf14243d048bed113b65b5300477c185efe483146b219`.
Aucune donnée utilisateur, aucun état historique et aucun code archivé
ne sont distribués avec le dépôt.

En Rust, la mutation abstraite passe par `CommandSession`. L’échec ne
change ni les octets du checkpoint ni les reçus ; une réouverture avant
relance retrouve l’état initial. La relance enregistre ensuite une seule
fois le résultat, y compris si un autre lecteur rejoue la même requête.
Ce contrôle n’ajoute aucune règle économique au socle et reste indépendant
du navigateur.

Le cas reste **partiel** dans l’inventaire : le test Rust ne remplace ni
l’ancien contrat HTTP ni la vraie opération de liquidation. La CI
publique n’a pas besoin de l’archive : elle exerce le checkpoint natif,
le parseur de preuve et les refus sur données inadéquates. Cette preuve
ne valide ni la récupération après coupure de courant ni la parité V1.
