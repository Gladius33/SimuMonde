# P01 : référence synthétique pour le scénario couplé

Ce scénario compare deux branches fictives d’un même exercice. Il ne
valide pas un modèle humain, ne simule aucun dispositif et ne fournit
aucune recommandation.

```sh
cargo build --locked --release -p simumonde-medical
target/release/simumonde-medical coupled-feedback
python3 scripts/verify-p01-coupled-feedback.py --binary target/release/simumonde-medical
```

La commande native émet quatre lignes de métadonnées et une ligne
d’en-tête TSV, puis dix observations. Chaque paire présente la branche
`open` puis `corrected` au même instant (1 000 à 5 000 ms).
`transfer_direction=none` correspond à un transfert entier nul ; il
n’indique ni égalité des concentrations ni absence d’un transfert réel
possible dans un autre modèle. La vérification lance cette commande ;
elle refuse toute différence de schéma, de nombre ou d’ordre des lignes,
de direction, d’horodatage ou de quantité entière. Pour les trois
colonnes décimales, son seuil est
`max(10⁻¹², 10⁻¹² × max(|observé|, |référence|))`.

## Calcul indépendant

Les deux branches partent d’une excursion nulle et de deux inventaires
de 50 nmol. Le fluide est tenu à l’équilibre par l’entrée constante de
`8 ln(2)` mL/s et son volume effectif est de 1 L. Le volume effectif
d’air est `1 L + excursion`. La perturbation vaut 1 cmH₂O au premier
palier d’une seconde, puis zéro. Dans la branche corrigée seulement, le
terme soustrait est la moitié de l’excursion précédente, bornée à
±0,25 cmH₂O ; la branche libre applique directement la perturbation.

Avec la demi-vie d’une seconde et la compliance de 1 L/cmH₂O retenues pour
cet exercice, la nouvelle excursion est la moyenne de la précédente et
de la valeur numérique de la commande. Pendant le calcul de transfert
sur ce pas, les volumes finaux sont traités comme constants. Si
`V_a` et `V_f` sont ces volumes, `A` l’inventaire d’air avant transfert
et `N` l’inventaire total, l’équilibre analytique est
`E = N / (1 + V_f/V_a)`. Le nouvel inventaire idéal est
`E + (A − E) exp(−0,5 × (1/V_a + 1/V_f))`, pour ce pas d’une seconde
avec une conductance fictive de 0,5 L/s. La différence signée avec `A`
donne la direction ; on tronque sa valeur absolue à l’entier inférieur,
puis on déplace exactement cette quantité en nanomoles.

| Fin (ms) | Excursion libre (L) | Excursion corrigée (L) | Inventaire d’air libre (nmol) | Inventaire d’air corrigé (nmol) |
|---:|---:|---:|---:|---:|
| 1 000 | 0,5 | 0,5 | 55 | 55 |
| 2 000 | 0,25 | 0,125 | 55 | 54 |
| 3 000 | 0,125 | 0,03125 | 54 | 52 |
| 4 000 | 0,0625 | 0,0078125 | 53 | 51 |
| 5 000 | 0,03125 | 0,001953125 | 52 | 51 |

Le vérificateur réalise ces calculs en décimal à 60 chiffres sans
appeler les modules Rust pour générer la référence. Les quantités
entières doivent conserver 100 nmol à chaque ligne. Les deux branches
utilisent les mêmes limites et le même ordre de calcul. Garder les
volumes de fin constants durant le transfert est un découpage
numérique : une autre subdivision peut modifier les résultats.
Le rapport ne prouve ni convergence générale, ni stabilité sous d’autres
entrées, ni précision ou utilité clinique.
