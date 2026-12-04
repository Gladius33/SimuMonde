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

## Charger son propre programme fictif

Outre l’exemple fixe, l’hôte accepte un TSV P01 composé de paliers
d’exactement 1 000 ms (au plus 128 paliers et 32 Kio). Le fichier source
régulier est lu à l’initialisation. Ses octets deviennent partie intégrante
du point de reprise avec l’horloge et l’état du modèle. La reprise n’a
pas besoin du fichier original ; elle ne lit et n’exécute aucun code du TSV.
Un dépassement de la fin du scénario annule toute la transaction,
y compris les paliers précédents de la même commande.

Pour construire après vérification une archive **locale** et neuve de
l’hôte natif, ajouter `--export-host p01-hote.zip` à la commande ci-dessus.
L’export est refusé si deux constructions isolées ne reproduisent pas les
mêmes octets sur la même cible.
L’archive contient l’exécutable vérifié, le reçu lié à la révision, le
scénario fictif `EXAMPLE.tsv` de six paliers et la notice. Vérifier son
empreinte obtenue séparément avant d’exécuter le contenu. L’export ne
publie rien et ne donne aucun droit de redistribution. Choisir un
répertoire privé compatible avec les liens physiques.

Depuis une nouvelle sortie extraite sur la cible correspondante, avec
`./external-p01-demo` (ou `external-p01-demo.exe` sous Windows) :

```sh
./external-p01-demo authored-init essai.bin EXAMPLE.tsv
./external-p01-demo authored-advance essai.bin p01-example-step-a 0 4000
./external-p01-demo authored-advance essai.bin p01-example-step-b 1 2000
./external-p01-demo authored-status essai.bin
```

Le parcours ne dépend ni d’Internet, ni d’une installation Rust à
l’exécution. Ce banc ne couvre pas de patients, de diagnostic ou
d’équipement, et ne constitue pas un produit clinique.
