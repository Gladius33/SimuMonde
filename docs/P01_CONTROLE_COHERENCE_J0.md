# J0 : contrôle de cohérence et liens manquants

État lu sur [la version épinglée du 18 décembre](https://github.com/Gladius33/SimuMonde/tree/b433c4edfce5e24e30eb5742e2ae29617c2902a1/docs). Contrôle documentaire, sans preuve de fonctionnement.

- Les 26 registres liés contiennent 393 fiches uniques, de C0001 à C0393 sans trou : 89 candidates distinctes, 181 agrégées, 123 reportées. Toutes sont `NON_EVALUE`.
- Les 103 identifiants K0001–K0103 sont uniques et sans trou. Aucune référence explicite vers une fiche C inexistante, ni dans les liens K ni dans les rattachements. Aucun cycle de rattachement C → C détecté. La vérification ne valide ni le sens physiologique des liens ni leur suffisance.
- Le tableau compte une mention **explicite dans la colonne Groupe** des liens K. Un lien peut compter pour plusieurs groupes. Une alliance peut hériter de travaux de ses groupes sans être vérifiée en tant qu’alliance.
- Les renvois V viennent de [la liste des variations saines d’âge](P01_VARIATIONS_SAINES_AGE_J0.md). Référence candidate ne veut pas dire que l’observable valide tout le groupe, ni tous les profils. Aucun profil d’âge complet ni groupe fonctionnel n’est déclaré vérifié.

| Groupe ou alliance | Liens K directs | Preuves d’âge déjà indexées |
|---|---:|---|
| G01 | 38 | V0001–V0003 |
| G02 | 6 | V0002–V0003 |
| G03 | 20 | V0004, V0005, V0010 |
| G04 | 4 | V0006 |
| G05 | 19 | V0007 |
| G06 | 1 | Aucune fiche V attribuée directement |
| G07 | 6 | V0013 |
| G08 | 15 | Aucune fiche V attribuée directement |
| G09 | 11 | V0011–V0012 |
| G10 | 10 | Aucune fiche V attribuée directement |
| G11 | 1 | Aucune fiche V attribuée directement |
| G12 | 2 | V0009 |
| G13 | 2 | V0008–V0009 |
| G14 | 5 | Aucune fiche V attribuée directement |
| G15 | 3 | V0001 |
| G16 | 7 | Aucune fiche V attribuée directement |
| L01 | 3 | Aucune fiche V attribuée directement |
| L02 | 1 | Aucune fiche V attribuée directement |
| L03 | 6 | Aucune fiche V attribuée directement |
| L04 | 3 | Aucune fiche V attribuée directement |
| L05 | 1 | V0009 |
| L06 | 1 | V0001 |

## Lacunes à traiter, par ordre de revue proposé

1. **G01 + G02 : fermer le trajet minimal cardio-respiratoire.** La spirométrie et les fréquences de repos ne valident pas ensemble les échanges gazeux, la réponse ventilatoire, la circulation et la récupération. Lister les entrées, sorties, stocks et conventions d’unités, puis repérer une série indépendante qui observe réellement plusieurs sorties dans le temps. Ne rien implémenter pendant J0.
2. **G06 : documenter le trajet effort–récupération.** Le seul lien direct ne suffit pas à séparer commande motrice, travail mécanique et demande métabolique. Prochaine revue : mesures d’effort et de récupération, comparables entre profils et indépendantes de l’ajustement envisagé.
3. **G11 : fermer le bilan minéral sans confondre flux et stock.** V0007 informe une partie de l’absorption du calcium, pas l’ensemble intestin–sang–rein–os. Distinguer absorption, variation du stock et pertes ; une donnée osseuse seule ne démontre ni l’absorption ni la rétroaction.
4. **G12/G13/L05 : poursuivre après les deux liens vestibulaires.** Le défaut « aucun lien direct » est levé depuis K0102–K0103. Les références V0008 et V0009 ne ferment ni la posture, ni une régulation complète de pression, ni la partie endocrine. L02 et L06 restent aussi à revoir : le nombre de liens directs n’est pas un seuil de clôture.

La cartographie n’est pas déclarée achevée. Avant clôture : vérifier le traitement de chaque entrée des référentiels retenus, justifier les regroupements et reports, documenter les couplages et la variabilité saine, et séparer preuves de référence, décisions d’architecture et statut logiciel. Ne pas produire de pourcentage de complétude sans dénominateur défini.
