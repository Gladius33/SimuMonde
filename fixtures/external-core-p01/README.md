# Banc P01 natif raccordé au socle neutre

Cet hôte d'exemple est extérieur au workspace et instancie deux
bibliothèques distinctes. Ni le socle ni P01 ne dépend de l'autre.
Il utilise une extension native de confiance statiquement choisie
par l'hôte, pas un chargeur de code ni un bac à sable.

Le banc fictif avance exactement quatre paliers d'une seconde. Son état
est enregistré dans la section propre à P01, dans le même point de
reprise que l'horloge du socle. Le programme contrôle leur temps commun
à chaque ouverture. L'exemple ne modélise ni cas clinique ni équipement.
Il n'emploie aucune interface, service réseau ou économie.

Depuis le dépôt de confiance avec Python 3.12 et Rust 1.100.1 :

```sh
python3 scripts/verify-external-core-p01.py --revision "$(git rev-parse HEAD)" \
  --cargo "$(rustup which cargo)" --rustc "$(rustup which rustc)"
```

Le contrôle extrait les SDK reliés à la révision indiquée et compile
l'exemple hors ligne et hors dépôt. Il copie le binaire seul avant de
supprimer les sources de construction temporaires. Il exécute ensuite
le parcours continu, un redémarrage avec pause et renvoi de reçu, et une
transaction tardive rejetée. Les deux modes réussis donnent exactement les
mêmes octets de modèle, pas le même historique de commandes. Lors du refus
tardif, même le fichier de l'horloge reste inchangé. Le JSON produit est
une preuve de ce banc fictif, ni une publication ni une validation de V1.
