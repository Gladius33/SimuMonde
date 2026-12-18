# J0 : contrôle de cohérence et liens manquants

État lu sur [la version de la cartographie du 18 décembre](https://github.com/Gladius33/SimuMonde/tree/e2ca6cb25d612ba5dcc25ae1016a0deb8fa95676/docs). Ce relevé est un contrôle documentaire ponctuel, pas un programme ni une preuve de fonctionnement.

- Les 25 registres liés contiennent 385 fiches uniques, de C0001 à C0385 sans trou : 89 candidates distinctes, 177 agrégées, 119 reportées. Toutes sont `NON_EVALUE`.
- Les 101 identifiants K0001–K0101 sont uniques et sans trou. Aucune référence explicite vers une fiche C inexistante, ni dans les liens K ni dans les rattachements de fiches. Aucun cycle de rattachement C → C détecté. Ce contrôle ne valide pas le sens physiologique des liens.
- Le décompte ci-dessous compte une mention **explicite dans la colonne Groupe** des liens K. Un lien peut compter pour plusieurs groupes. Une alliance peut hériter de travaux de ses groupes sans être vérifiée en tant qu’alliance. Zéro signifie qu’aucun lien ne porte encore directement cet identifiant, pas que la carte ignore le système.
- Les renvois V viennent de [la liste des variations saines d’âge](P01_VARIATIONS_SAINES_AGE_J0.md). Une référence repérée ne couvre pas tous les profils. Aucun profil d’âge complet ni groupe fonctionnel n’est déclaré vérifié.

| Groupe ou alliance | Liens K directs | Preuves d’âge déjà indexées |
|---|---:|---|
| G01 | 38 | V0001–V0003 |
| G02 | 6 | V0002–V0003 |
| G03 | 20 | V0004 repérée ; V0005 à sourcer |
| G04 | 4 | V0006 à sourcer |
| G05 | 19 | V0007 à sourcer |
| G06 | 1 | Aucune fiche V attribuée directement |
| G07 | 6 | Aucune fiche V attribuée directement |
| G08 | 15 | Aucune fiche V attribuée directement |
| G09 | 11 | Aucune fiche V attribuée directement |
| G10 | 10 | Aucune fiche V attribuée directement |
| G11 | 1 | Aucune fiche V attribuée directement |
| G12 | 1 | Aucune fiche V attribuée directement |
| G13 | 0 | Aucune fiche V attribuée directement |
| G14 | 5 | Aucune fiche V attribuée directement |
| G15 | 3 | V0001 |
| G16 | 7 | Aucune fiche V attribuée directement |
| L01 | 3 | Aucune fiche V attribuée directement |
| L02 | 1 | Aucune fiche V attribuée directement |
| L03 | 6 | Aucune fiche V attribuée directement |
| L04 | 3 | Aucune fiche V attribuée directement |
| L05 | 0 | Aucune fiche V attribuée directement |
| L06 | 1 | V0001 |

**À traiter avant clôture :** G13 et L05 n’ont aucun lien K direct. À documenter en priorité quand le périmètre anatomique et les références le permettent : trajet d’information sens → commande → retour moteur, puis relation avec régulation autonome ou endocrine, avec observations distinctes à chaque interface. G06, G11, G12 et L02/L06 n’ont chacun qu’un lien direct ; ce sont des points de revue, pas une mesure de valeur ou de complétude. La couverture d’âge, la revue du grain et la validation indépendante restent des critères séparés.
