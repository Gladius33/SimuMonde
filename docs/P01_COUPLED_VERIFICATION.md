# P01 : vérification du scénario calculé assemblé

Ce cas fictif utilise des équations linéaires écrites pour le projet, sans
donnée patient, modèle tiers ou bibliothèque scientifique externe. Le
[choix des modèles](P01_FIRST_MODELS_ADR.md) distingue les références
consultées des éléments incorporés. Aucune licence ou redistribution n’est
autorisée par ce dossier.

Depuis une compilation isolée de `simumonde-medical`, exécuter :

```sh
python3 scripts/verify-p01-coupled.py --binary target/release/simumonde-medical
```

Le contrôle lit le TSV v1 du vrai binaire. Il calcule indépendamment, en
décimaux de précision 50, les trois étapes d’une seconde. Les deux
mécaniques ont chacune une demi-vie d’une seconde. Le volume artériel
reste à 8 mL pour une entrée tenue à 8 ln(2) mL/s. L’excursion d’air, de
zéro initialement, tend successivement vers 0, −0,5 et +0,5 L. Les volumes
effectifs attendus sont (1, 0,75, 1,125) L côté air et 1 L côté fluide.
Ces volumes sont reconstruits sans utiliser le TSV.

À chaque étape l’échange conserve le total de 100 nmol et se rapproche de
`A* = 100 V_air / (V_air + V_fluide)` avec un facteur exponentiel
`exp[−0,5 (1/V_air + 1/V_fluide) × 1 s]`. L’oracle calcule l’inventaire
d’air continu avant mise en nombres entiers puis vérifie la direction,
l’entier transféré, le bilan et la chaîne des inventaires, exactement.
L’écart d’arrondi à chaque pas reste inférieur à 1 nmol dans ce cas. Les
cinq colonnes flottantes sont comparées avec une tolérance absolue ou
relative au résultat de référence de 10⁻¹² dans l’unité de la colonne.
Le rapport expose aussi la référence non arrondie et l’écart de
quantification, sans réutiliser les valeurs de sortie pour calculer l’oracle.

Ce contrôle qualifie un exemple borné de composition numérique. Il ne
mesure pas l’erreur due à l’hypothèse des volumes de fin de pas pendant
l’échange, ne prouve pas l’équivalence d’une subdivision avec des volumes
variables, et ne valide aucune physiologie humaine ni aucun usage clinique.
