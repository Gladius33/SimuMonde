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

## Contrôle de frontière G15 / L06 — du prénatal au postnatal

Sur l’instantané `8a46775`, la colonne Groupe donne **10 liaisons pour G15**, dont **8 aussi rattachées à L06** ; ne pas additionner ces comptes. Les repères et preuves candidates sont détaillés dans la [cartographie](P01_CARTOGRAPHIE_ORGANISME.md) et le [registre des variations d’âge](P01_VARIATIONS_SAINES_AGE_J0.md). Ce tableau fixe des frontières à vérifier, pas une machine d’états déjà validée.

| Phase ou contrôle | Trajets à distinguer | Vérification encore nécessaire |
|---|---|---|
| AGE-00 : perfusion de part et d’autre du placenta | Entrée et drainage maternels K0115/K0116 → C0420 ; circuit fœtal K0112 → C0422 ; transfert de substance K0113 à C0423. | V0029 compare des bilans globaux ou des observables régionaux. Il manque un contrôle de frontière qui suive stock et transfert sur la même fenêtre. Un débit utérin en amont ne vérifie pas le débit fœtal. |
| AGE-00 : partage du retour ombilical | K0073/K0098 bornent les voies ombilicales ; K0117 répartit l’arrivée veineuse entre branche hépatique et canal veineux. | V0031 donne débit et fraction à certains âges gestationnels. Ne pas additionner la dérivation au débit ombilical total, ni fusionner le contrôle fœtal avec le retour hépatique adulte. |
| AGE-00 : compartiment amniotique | K0118 décrit une contribution urinaire à C0434, pas tout le bilan. | V0033 mesure le remplissage vésical ; V0034 le stock, sur d’autres cohortes et fenêtres. Manquent notamment des preuves distinctes pour ingestion, flux membranaires et contribution pulmonaire. |
| AGE-01 : interruption du retour placentaire | K0112 n’est plus un trajet d’apport continu lorsque la circulation ombilicale est interrompue ; un signal portocave K0117 peut encore être détecté d’après V0032. | Traiter le temps depuis la naissance et celui depuis l’interruption ombilicale comme deux repères distincts lorsque le protocole les documente. Aucun réancrage du débit placentaire sur un ligament. |
| AGE-01 : trois passages à observer séparément | K0065 artériel, K0111 interatrial, K0117 veineux. V0001/V0027, V0028 et V0032 apportent des observables propres. V0024 donne saturation préductale et fréquence, pas une mesure de ces passages. | Ne pas déduire d’un signal absent une transformation anatomique ; ne pas faire fermer les trois passages au même instant par défaut. Il reste à qualifier les données de phase, de direction et de détectabilité, sans extrapoler des enfants à terme aux prématurés. |

**Conditions pour fermer ce sous-ensemble de J0** : documenter les frontières et décisions de grain des flux encore manquants ; relier à chaque observable une source, une fenêtre ou un motif d’impossibilité explicite ; séparer les stades non observés et les variantes hors référence saine. Un rapprochement réussi n’est pas une preuve de fonctionnement. Aucun profil ni statut logiciel n’est qualifié ici.

### Mise à jour du sous-contrôle amniotique

Les nouveaux repères ne ferment pas le bilan de C0434. Garder les observables suivants séparés :

| Trajet ou quantité | Repère et preuve candidate | Limite |
|---|---|---|
| Apport urinaire | K0118 / V0033 | Estimation sur le remplissage vésical ; pas le volume net vers la cavité dans chaque fenêtre. |
| Passage digestif | K0119 / V0039 | Sens et nombre d’événements visibles ; pas le débit net ingéré. |
| Déplacement dans les voies respiratoires fœtales | K0120 / V0040 | Vitesses locales et mouvements ; pas de sécrétion nette vers la cavité. |
| Volume amniotique | C0434 / V0034 | Mesure ou estimation d’un stock ; pas une mesure de ses contributions élémentaires. |
| Passage membranaire | Non quantifié dans ces preuves | Ne pas construire une valeur résiduelle en soustrayant des observations de cohortes ou de fenêtres différentes. |

Les nouveaux rapprochements restent des propositions ; aucun statut de fonctionnement ne change.

## Audit de cohérence du 22 décembre — instantané `bcb5814`

- Les **37 registres liés** contiennent exactement **440 fiches C0001–C0440**, sans trou ni doublon : 89 candidates distinctes, 198 agrégées et 153 reportées. Les rattachements internes renvoient à une fiche existante et ne forment pas de cycle. Les 440 statuts restent `NON_EVALUE`.
- Les **121 lignes K0001–K0121** sont continues et uniques. Aucun identifiant C orphelin dans la colonne des participants. Comptes directs, non additifs, dans la colonne Groupe : **G01 40**, **G02 7**, **G05 21**, **G15 13**, **L06 11**.
- Les **41 identifiants V0001–V0041** sont repérables dans la carte et les documents de preuve qu’elle lie. Ce contrôle vérifie leur présence, pas la qualité de chacune des données ni leur indépendance.
- Dans le contrôle amniotique, le passage membranaire précédemment indiqué « non quantifié » est désormais raccordé par **K0121/V0041** : mesure expérimentale sur tissu, sans qualification du débit in vivo. K0118, K0119 et K0120 restent distincts et ne peuvent pas être additionnés comme trois flux mesurés.

La continuité des identifiants ne ferme pas la cartographie : les rapprochements terme par terme, profils sains et preuves de fonctionnement restent à traiter. Aucun code ni critère V1 modifié.
