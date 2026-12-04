# P01 : deux cas analytiques reproductibles

Ce contrôle vérifie la cohérence numérique de deux démonstrations **isolées et
fictives**. Il ne valide ni un modèle humain, ni un cas clinique, ni le module
assemblé. Les valeurs sont choisies pour obtenir une demi-vie d’une seconde.
Aucune mesure ni donnée de patient n’est utilisée.

## Exécuter le contrôle

Depuis la racine du dépôt, avec Rust et Python 3 :

```sh
cargo build --locked --release -p simumonde-medical
python3 scripts/verify-p01-analytic.py --binary target/release/simumonde-medical
```

Le script lance séparément les deux vraies commandes. Il exige le schéma TSV
v1, les colonnes attendues et exactement deux instants (1 000 et 2 000 ms).
Pour chaque grandeur finie, il accepte
`|observé − référence| ≤ max(10⁻¹², 10⁻¹² × max(|observé|, |référence|))`,
dans l’unité de la colonne. L’horodatage, lui, doit correspondre exactement.
Le rapport JSON contient les valeurs de référence et les valeurs observées.
Un schéma ou une valeur non conforme produit un code de sortie non nul,
sans rapport de réussite. Le référentiel est calculé dans Python avec des
décimaux de précision 50, avant conversion en flottants pour la comparaison ;
il ne lit aucun résultat attendu dans le code Rust.

## Cas A : compartiment respiratoire passif

Soit `V` l’excursion de volume en L, `P_a` la pression de voie aérienne
maintenue en cmH₂O, et `V* = C P_a` le volume d’équilibre. Dans ce cas
`C = 2 L/cmH₂O`, `RC = 1/ln(2) s`, et `V(0) = 8 L`. Sur un intervalle
de durée `t` en secondes, `V(t) = V* + (V(0) − V*) × 2⁻ᵗ`.
La pression alvéolaire vaut `V/C`, le débit moyen `ΔV/t` et le débit à
la fin `(V* − V) ln(2)`. Les signes indiquent le sens du flux du modèle.

| Fin (ms) | P_a (cmH₂O) | V (L) | Pression alvéolaire (cmH₂O) | ΔV (L) | Débit moyen (L/s) | Débit final (L/s) |
|---:|---:|---:|---:|---:|---:|---:|
| 1 000 | 4 | 8 | 4 | 0 | 0 | 0 |
| 2 000 | 0 | 4 | 2 | −4 | −4 | −4 ln(2) |

## Cas B : réservoir artériel passif

Soit `V` le stockage excédentaire en mL, `Q` le débit entrant maintenu
en mL/s, et `V* = Q/ln(2)`. Dans ce cas `C = 2 mL/mmHg`,
`RC = 1/ln(2) s`, `V(0) = 8 mL`, et la référence aval vaut 1 mmHg.
La même forme fermée donne le stockage final. La pression relative vaut
`V/C`, la pression amont vaut `1 + V/C` et le débit sortant final vaut
`V ln(2)`. Le volume sortant intégré se déduit indépendamment du bilan
`V_initial + Q × t − V_final`.

| Fin (ms) | Entrée maintenue (mL/s) | V (mL) | P relative (mmHg) | P amont (mmHg) | Débit sortant final (mL/s) | Volume entré (mL) | Volume sorti (mL) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 000 | 8 ln(2) | 8 | 4 | 5 | 8 ln(2) | 8 ln(2) | 8 ln(2) |
| 2 000 | 0 | 4 | 2 | 3 | 4 ln(2) | 0 | 4 |

Ces cas ne testent que deux paliers d’une seconde avec résistance et
compliance constantes, volumes de 4 à 8 unités dans leurs unités
respectives, et entrée nulle au second palier. Ils ne couvrent pas les
paramètres extrêmes, le très petit pas, le régime discontinu à l’intérieur
d’un pas, l’erreur cumulée, ni la précision sur une longue trajectoire.
La tolérance vérifie ces exemples ; elle ne constitue pas une borne
d’erreur générale ni une garantie d’identité binaire entre plateformes.

## Cas C : audit d’arrondi du transfert à volumes constants

```sh
target/release/simumonde-medical transfer-audit
```

Sans argument, la commande exécute le transfert synthétique isolé, sans
données ni fichiers. Après les métadonnées `schema=1`, `fixture=transfer-audit`,
`intended_use=fictional-simulation` et `scope=fixed-volume-integer-rounding`,
elle émet six lignes TSV, dans l’ordre de 1, 2, 4, 8, 20 et 40 sous-pas.
Les colonnes sont `partitions`, `step_ms`, `final_air_nmol`,
`analytical_air_nmol`, `error_nmol` et `bound_nmol`.
`bound_nmol` est une borne **exclusive** pour ce cas : un nanomole par
sous-pas, car chaque troncature retranche moins d’un nanomole et la
dynamique suivante contracte cet écart.

Sur quatre secondes et deux volumes fixes de 1 L, la quantité initiale
côté air est de 120 019 nmol et côté fluide de 9 013 nmol. La solution
analytique donne 67 984,9375 nmol côté air après quatre demi-vies d’une
seconde. Le rapport compare cette valeur à la quantité entière réellement
obtenue, et n’émet aucune ligne si l’audit échoue. Il ne couvre ni l’erreur
de découplage du scénario assemblé, ni les volumes variables, ni une
dynamique clinique.
