# J0 : contrôle de cohérence et liens manquants

État lu sur [la version épinglée du 18 décembre](https://github.com/Gladius33/SimuMonde/tree/d605d6921afc7f4376176e140f102fba4fdc9790/docs). Contrôle documentaire, sans preuve de fonctionnement.

- Les 29 registres contiennent **415 fiches uniques**, C0001–C0415 sans trou : 89 candidates distinctes, 198 agrégées, 128 reportées. Toutes sont `NON_EVALUE`.
- Les **110 identifiants K0001–K0110** sont uniques et sans trou. Aucune référence explicite vers une fiche C inexistante, ni dans les liens K, ni dans les rattachements, ni dans les tables TA2. Aucun cycle de rattachement C → C détecté.
- Dans les 30 tables TA2, **2 588 identifiants distincts** : 1515–1669, 1845–1973, 3133–5362, 7040–7113. Chaque entrée est annotée `VERIFIE_SOURCE` et chaque décision `A_REVOIR`. Les fiches histologiques TH08 sont suivies séparément. Ces contrôles ne prouvent ni exhaustivité, ni adéquation du grain, ni validité des liens physiologiques.
- Les renvois V viennent de [la liste des variations saines d’âge](P01_VARIATIONS_SAINES_AGE_J0.md) : **18 fiches candidates**, aucun des neuf profils d’âge qualifié. Les liens ne comptent que les mentions explicites dans la colonne Groupe ; un lien peut contribuer à plusieurs groupes. Une fiche portant sur un seul résultat ne valide pas toute l’alliance.

| Groupe ou alliance | Liens K directs | Preuves d’âge déjà indexées |
|---|---:|---|
| G01 | 38 | V0001–V0003, V0014–V0015, V0018 |
| G02 | 6 | V0002–V0003, V0014–V0015, V0018 |
| G03 | 22 | V0004, V0005, V0010 |
| G04 | 4 | V0006 |
| G05 | 20 | V0007 |
| G06 | 5 | V0016–V0018 |
| G07 | 6 | V0013 |
| G08 | 15 | Aucune fiche V attribuée directement |
| G09 | 11 | V0011–V0012 |
| G10 | 10 | Aucune fiche V attribuée directement |
| G11 | 4 | Aucune fiche V attribuée directement |
| G12 | 2 | V0009 |
| G13 | 5 | V0008–V0009 |
| G14 | 5 | Aucune fiche V attribuée directement |
| G15 | 3 | V0001 |
| G16 | 7 | Aucune fiche V attribuée directement |
| L01 | 3 | Aucune fiche V attribuée directement |
| L02 | 1 | V0018 |
| L03 | 6 | Aucune fiche V attribuée directement |
| L04 | 4 | Aucune fiche V attribuée directement |
| L05 | 1 | V0009 |
| L06 | 1 | V0001 |

## Lacunes à traiter, par ordre de revue proposé

1. **G01 + G02 : préciser la preuve cardio-respiratoire conjointe.** V0014 est une étude d’hypoxie dont les séries sont sur demande ; V0018 est ouverte et observe conjointement marche, respiration et fréquence cardiaque, mais pas le débit cardiaque. Inspecter le dictionnaire, le manifeste temporel et une comparaison de référence avant de retenir un protocole ; ne pas combiner des cohortes distinctes comme une mesure commune.
2. **G06 : relier force, mouvement et effort sans assimiler réflexe et marche volontaire.** Le genou et la cheville ont des trajets documentés, la marche a une preuve candidate par âge. Contact du pied, contribution des muscles et part de la commande volontaire restent ouverts ; une mesure EMG ou de réaction au sol ne suffit pas à les déduire.
3. **G11 : fermer le bilan minéral sans confondre flux et stock.** Absorption, stockage osseux, excrétion urinaire et signal parathyroïdien sont distincts. Restent à documenter phosphate, vitamine D, plages saines d’âge et données conjointes ; les sources qui concernent chacune une observable ne démontrent pas la boucle entière.
4. **Chapitre TA2 3 : terminer la couverture de la colonne, du thorax et du membre supérieur.** La plage 1670–1844 n’est pas auditée ici. TH08 et les décisions de grain restent à traiter même quand une plage anatomique est intégralement vérifiée.

J0 reste ouvert. Pas de pourcentage de complétude sans dénominateur défini. Pas de reprise du développement avant la cartographie achevée ; ne pas assimiler décrit, implémenté et vérifié.

## Actualisation du 21 décembre — instantané `4fe28e2`

- Les **31 registres liés** contiennent **423 fiches uniques** C0001–C0423, sans trou : 89 candidates distinctes, 198 agrégées et 136 reportées. Les 423 statuts sont `NON_EVALUE`.
- Les **113 lignes K** sont uniques et continues, sans référence C orpheline dans la colonne des participants. Aucun cycle dans les rattachements directs C → C. Ces contrôles ne couvrent pas les correspondances externes de chaque table anatomique ou histologique.
- Les **29 preuves V0001–V0029** sont repérables dans la carte et ses documents liés. V0021 existait mais n’était plus accessible par l’index principal ; son lien a été rétabli. Aucun profil qualifié.
- Rattachements directs en colonne Groupe : **G01 39**, **G15 6**, **L06 4**. Pour ces trois groupes, l’écart avec l’instantané du 18 décembre provient de K0111–K0113. Les rattachements apparaissent maintenant dans la colonne dédiée ; une liaison n’est comptée qu’une fois au total, même si elle alimente plusieurs groupes.
- L’ancien point sur les numéros TA2 manquants de la colonne et du thorax est historique : le [contrôle de périmètre](P01_MATRICE_PERIMETRE_J0.md) couvre désormais les positions TA2 1–7113, avec la position 2259 sans libellé. Cela ne ferme ni le raccord fonctionnel ni la couverture TE2. Aucun test du moteur ni nouveau critère V1 ne découle de cet audit.
