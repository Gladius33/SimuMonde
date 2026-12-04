# P01 : preuves de développement, itérations 608 à 652

État fusionné au 4 décembre 2026. Le registre `ETAT_ITERATION.json`
suit les numéros fusionnés et les preuves ; `docs/SUIVI_ITERATIONS.tsv`
suit séparément les critères. Ce n’est ni une version publiée ni une
qualification médicale ou de la V1.

| Lot fusionné | Fonction vérifiée sur le moteur natif P01 | CI native Linux / Windows / macOS |
|---|---|---|
| 608–610 | Source TSV bornée, phases réciproques atomiques et trace temporelle observable. | [47289928828](https://github.com/Gladius33/SimuMonde/actions/runs/47289928828), 827 / 826 / 826 |
| 611–613 | État réciproque fixe de 120 octets, restauration et enregistrement sans écrasement. | [47290221059](https://github.com/Gladius33/SimuMonde/actions/runs/47290221059), 833 / 832 / 832 |
| 614–616 | Contrôle du préfixe et de la source avant reprise ; deux coupures reproduisent le suffixe exact. | [47290461609](https://github.com/Gladius33/SimuMonde/actions/runs/47290461609), 838 / 837 / 837 |
| 617–619 | Comparaison à une trajectoire de référence ; distingue erreur d’alignement et écart numérique. | [47290689417](https://github.com/Gladius33/SimuMonde/actions/runs/47290689417), 844 / 843 / 843 |
| 620–622 | Futur alternatif après vérification du préfixe exécuté, sans modifier la sauvegarde. | [47290817843](https://github.com/Gladius33/SimuMonde/actions/runs/47290817843), 849 / 848 / 848 |
| 623–625 | Deux grilles emboîtées, adaptation bornée et bilan de transfert sur la phase entière. | [47291167659](https://github.com/Gladius33/SimuMonde/actions/runs/47291167659), 854 / 853 / 853 |
| 626–628 | Courants volumiques opposés à stocks fixes ; le traceur se redistribue malgré le bilan de liquide nul. | [47292599987](https://github.com/Gladius33/SimuMonde/actions/runs/47292599987), 860 / 859 / 859 |
| 629–631 | Le donneur suit le signe du débit lors d’une inversion ; conservation des stocks vérifiée. | [47292823174](https://github.com/Gladius33/SimuMonde/actions/runs/47292823174), 866 / 865 / 865 |
| 632–634 | Deux transferts bruts dans une même phase malgré une inversion ; rejette un donneur initial insuffisant. | [47293359544](https://github.com/Gladius33/SimuMonde/actions/runs/47293359544), 872 / 871 / 871 |
| 635–637 | Kit natif hors ligne, vérification avant exécution puis installation après deux reprises exactes. | [47294279191](https://github.com/Gladius33/SimuMonde/actions/runs/47294279191), 872 / 871 / 871 |
| 638–640 | Reçus natifs d’une même révision, matrice de confiance séparée et refus d’un exécutable qui ne correspond pas à sa preuve. | [47294923244](https://github.com/Gladius33/SimuMonde/actions/runs/47294923244), 872 / 871 / 871 |
| 641–643 | Relais fictif à mémoire ; essais avec et sans relais confrontés à une récurrence scalaire indépendante. | [47295263305](https://github.com/Gladius33/SimuMonde/actions/runs/47295263305), 878 / 877 / 877 |
| 644–646 | Piloter, sauvegarder et reprendre un essai à l’octet près en vérifiant aussi la mémoire du relais. | [47295688509](https://github.com/Gladius33/SimuMonde/actions/runs/47295688509), 883 / 882 / 882 |
| 647–649 | Vue causale bornée ; silence avant le premier palier, indisponibilité et zéro sont distingués. | [47296150150](https://github.com/Gladius33/SimuMonde/actions/runs/47296150150), 888 / 887 / 887 |
| 650–652 | Paroi, liquide et traceur avancent ensemble ; deux phases confrontées à des références analytiques sur les binaires installés. | [47296905605](https://github.com/Gladius33/SimuMonde/actions/runs/47296905605), 891 / 890 / 890 |

Pour 652, le checkout réellement testé est
`85ba66b3edec2964765519c2b12375cf06f133ae` et le commit fusionné
`4046aa64915785c08ae5a2c67cb3c49011541f17`. Ils ont le même arbre
`82e4fd14875b33febcca31bf82e59a4c7878aaa4`. Les preuves des reçus sont
rattachées à la révision construite, pas recopiées au nom d’une autre.
Le tableau compte les tests de l’espace Rust toutes fonctionnalités,
sans répétitions des profils isolés. Le test de terminaison forcée de
l’écrivain explique le test Linux supplémentaire. Les tests Python
d’intégrité et d’installation sont distincts.

Les réservoirs fictifs, le relais mathématique et les transports inertes
ne constituent ni un modèle patient ni un calcul de saturation, un
traitement, un instrument ou un bilan d’énergie couplée. L’empreinte
désigne des octets précis, pas le droit de les distribuer ni l’identité
de leur auteur. La parité historique et les critères de V1 n’ont pas
changé. P01-12 reste ouvert.

### Contrôle indépendant du socle neutre

Sur la révision fusionnée 637
`1663ff19de3dbb3cd3fdda0f909820c8a7339413`, sous Linux, le paquet
neutre extrait rejoue quatre événements au tick 4, avec deux intervalles
identiques au mode séquentiel. Le consommateur externe ne dépend que
de `simumonde-core`. Les profils isolés du socle et du démonstrateur
médical ont chacun un seul paquet dans leur graphe Cargo. Six tests
d’extension et la terminaison forcée de l’écrivain passent, sans
économie ni interface. Ces contrôles répétés ne qualifient pas la
compatibilité des archives historiques.
