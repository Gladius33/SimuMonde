# Démonstration native Centre / Est

Depuis la racine du dépôt, sur un répertoire privé et local :

```sh
cargo run --locked -p simumonde-agents --no-default-features \
  --features economy,navigation,behavior,social --bin simumonde-paired-market -- \
  demo ./paired-markets.state
```

Le fichier doit être **nouveau**. La commande ne remplace jamais un fichier déjà
présent. Elle joue un scénario borné à quatre résidents synthétiques sur les
bâtiments historiques du Centre et de l'Est, dans cet ordre :

1. Mettre les résidents en file, fermer le Centre et isoler la voie de fret.
   L'Est encaisse une vente : le transfert de file conserve l'ancienneté.
2. Fermer puis rouvrir le fichier économique, retrouver cette vente et cette
   file, rouvrir le Centre et la route, et servir les deux marchés.
3. Atteindre la frontière économique suivante. La paie verse effectivement 2 et
   3 selon les débiteurs d'origine ; l'Est achète 3 unités à la ferme avec le
   reste de sa caisse. Le total de monnaie des deux marchés, de la ferme et des
   quatre portefeuilles reste 80.

La sortie TSV donne les agrégats lus dans le moteur, pas des valeurs estimées :
caisses et stocks, état de la route, total des portefeuilles, demandes et dettes.
L'option `--uninterrupted` change uniquement la présence de la réouverture au
milieu du parcours. Le fichier final est identique octet pour octet.

Pour vérifier le résultat ensuite, sans écrire :

```sh
cargo run --locked -p simumonde-agents --no-default-features \
  --features economy,navigation,behavior,social --bin simumonde-paired-market -- \
  inspect ./paired-markets.state
```

La commande est hors ligne. Les arrivées synthétiques sont placées selon le
catalogue de navigation réel ; le moteur ne simule pas leurs décisions de
trajet dans cette démo. Le fichier reprend **l'économie et la file de service**,
pas le monde ni les itinéraires. La reprise démontrée est
celle d'un fichier natif avec un seul rédacteur ; elle n'est pas une garantie
après coupure de courant. Cette démo n'utilise ni aide publique simulée
ni argent réel.
