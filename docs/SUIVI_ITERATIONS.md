# Suivi des itérations livrables SimuMonde

**Référence de comptage v1, 3 décembre 2026.** Ce registre complète la
[feuille de route](../ROADMAP.md) sans modifier son ordre ou son périmètre :
**socle commun et portage M01–M07 d’abord, moteur médical P01 ensuite**.
P01 devra disposer d’un paquet et d’essais autonomes ; ni l’économie, ni l’affichage,
ni un jeu externe ne sont des dépendances obligatoires.

La [liste d’acceptation numérotée](SUIVI_ITERATIONS.tsv) contient 89
itérations de suivi, chacune avec un résultat observable et, quand
elle existe, sa preuve. Les subdivisions P01 distinguent notamment les
essais cardiovasculaire et respiratoire indépendants de leur composition.
Les domaines ultérieurs sont des premières tranches techniques bornées,
pas une promesse de couverture universelle.

| Chantier | Validées au point de départ | Total prévu |
| --- | ---: | ---: |
| Socle commun M01–M07 | 12 | 28 |
| P01 Médical | 0 | 12 |
| P02 Économie | 0 | 6 |
| P03 Territoire et mobilité | 0 | 6 |
| P04 Social et démographie | 0 | 6 |
| P05 Agriculture et environnement | 0 | 6 |
| P06 Sécurité | 0 | 6 |
| P07 Militaire | 0 | 6 |
| P08 Justice et gouvernance | 0 | 6 |
| P09 Intégration World | 0 | 7 |
| **Tout le programme** | **12** | **89** |

Pour le premier produit médical, le chemin prévu représente **12/40**
au point de départ : 28 étapes du socle et 12 médicales. Un état à
0/6 pour un domaine ne signifie pas qu’aucun code associé n’existe :
par exemple, le portage des anciennes règles économiques relève du socle ;
il ne termine pas simultanément la qualification d’un produit économique autonome.

## Règles des bilans

- Compter une étape une seule fois, quand son critère complet a une preuve
  vérifiée sur le code fusionné. Une branche, des travaux partiels ou une
  promesse ne la terminent pas. Les épreuves par OS ou par profil sont
  mentionnées séparément quand elles constituent le reste du critère.
- Mettre à jour la ligne après la vérification, avec un test, une PR ou un
  artefact précis. Les trois états sont `a_faire`, `en_cours` et
  `validee`. Signaler une preuve devenue invalide au lieu de l’ignorer.
- À chaque bilan, donner les fractions du socle et de chacun des P01–P09,
  puis le total et l’écart depuis le dernier bilan. Indiquer aussi le
  chemin socle + P01, et le verrou concret suivant. Un bilan ne change
  pas les données du dépôt.
- La numérotation historique de développement (ex. itération 352) et
  les nombres de tests Rust et de cas de parité restent **des indicateurs
  distincts**. Ils ne s’additionnent pas avec les 89 étapes et n’en donnent
  pas un pourcentage d’effort ou de délai.
- Ce dénominateur est une référence de comptage, pas une date de livraison.
  Si l’ampleur réelle exige une nouvelle ligne ou un découpage, conserver
  les preuves et présenter le changement de périmètre et les anciens/nouveaux
  totaux. Ne jamais modifier les chiffres silencieusement.

Le tableau ci-dessus fixe le point de départ et ne doit pas être édité
à chaque progrès. Pour compter les états courants de la liste :

```sh
python3 scripts/count-deliverable-iterations.py
python3 scripts/count-deliverable-iterations.py --json
```

### Vérifier le numéro Git d'un bilan et le retard du registre

Pour le flux récent par fusions de trois commits, partir d'un bilan déjà
vérifié (SHA du commit sur le premier parent, et numéro exact) et auditer
la nouvelle tête de `main` après actualisation du dépôt :

```sh
git fetch origin main
python3 scripts/audit-merged-iterations.py \
  --base 3d1441ea3221a3a0869bc310f1fc17f5fcd7e598 --base-iteration 1042 \
  --head "$(git rev-parse refs/remotes/origin/main)"
```

Le rapport en lecture seule distingue `integrated_iteration`,
`registered_iteration` et leur écart. `lots` identifie les fusions du
premier parent, jamais les branches en attente. Un correctif de registre
sans numéro n'ajoute pas d'itération ; un numéro manquant, en double, un
registre en avance ou une base hors de ce chemin font échouer le contrôle.

Ce contrôle ne certifie ni la CI, ni le périmètre fonctionnel d'un commit,
ni une décision de livraison. Les critères et leur total restent dans
`SUIVI_ITERATIONS.tsv`. Ne pas remplacer un des deux décomptes par l'autre.

### Décompte par lot et critères, sans confusion

```sh
python3 scripts/audit-merged-iterations.py --repo . \
  --base SHA_POINT_PRECEDENT --base-iteration NUMERO_POINT_PRECEDENT \
  --head SHA_MAIN_VERIFIE --with-plan \
  --companion SHA_FUSION:SHA_CORRECTION_HORS_NUMEROTATION
```

Omettre `--companion` lorsqu’aucune correction non numérotée n’a été
fusionnée dans un lot. Une exclusion est facultative mais jamais implicite :
elle doit désigner ce commit et sa fusion par leurs deux SHA complets et
apparaît dans le résultat. Les corrections, preuves et synchronisations
isolées n’ajoutent aucune itération numérotée.

La répartition par module vient du nom déclaré de la branche et de la
plage effectivement fusionnée ; les lots sans déclaration restent
`unclassified`. Les critères sont un second décompte, lu à la même
révision Git que le bilan, pas dans la copie de travail. P01 désigne ici
le démonstrateur technique. Ni les critères inscrits ni les numéros Git
ne constituent par eux-mêmes une preuve de qualification clinique,
d’autorisation de diffusion ou de livraison V1.
