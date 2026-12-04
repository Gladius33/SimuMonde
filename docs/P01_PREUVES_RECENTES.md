# P01 : preuves de développement, itérations 608 à 682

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
| 653–655 | Essai couplé piloté par TSV et cinq canaux d’observation causale. | [47298854709](https://github.com/Gladius33/SimuMonde/actions/runs/47298854709), 895 / 894 / 894 |
| 656–658 | Sauvegarde exacte des trois composantes, deux coupures et rejet d’un traceur changé à temps égal. | [47299129453](https://github.com/Gladius33/SimuMonde/actions/runs/47299129453), 899 / 898 / 898 |
| 659–661 | Deux futurs depuis le même état : différence observée, sur la même grille, au second palier. | [47299446008](https://github.com/Gladius33/SimuMonde/actions/runs/47299446008), 903 / 902 / 902 |
| 662–664 | Deux grilles emboîtées et budgets du palier complet, y compris un calcul rejeté sans subdivision. | [47299771417](https://github.com/Gladius33/SimuMonde/actions/runs/47299771417), 907 / 906 / 906 |
| 665–667 | Correctif de rejet à l’inversion et références terminales indépendantes à 32 et 64 sous-pas. | [47300328474](https://github.com/Gladius33/SimuMonde/actions/runs/47300328474), 911 / 910 / 910 |
| 668–670 | Sauvegarde de la reprise à pas adaptatifs et rejeu exact aux deux points de coupure ; maillage fin [2, 16, 2]. | [47300802812](https://github.com/Gladius33/SimuMonde/actions/runs/47300802812), 916 / 915 / 915 |
| 671–673 | Changement ponctuel de coefficients sans saut d’état ; l’effet sur le traceur apparaît après le premier pas modifié. | [47301564874](https://github.com/Gladius33/SimuMonde/actions/runs/47301564874), 921 / 920 / 920 |
| 674–676 | Reprise d’un changement fictif avant, à et après sa frontière ; même trace et refus des entrées différentes. | [47303191526](https://github.com/Gladius33/SimuMonde/actions/runs/47303191526), 926 / 925 / 925 |
| 677–679 | Le banc P01 et l’horloge du socle reprennent ensemble, sans dépendance entre bibliothèques. Le dernier pas invalide annule le lot. | [47304265652](https://github.com/Gladius33/SimuMonde/actions/runs/47304265652), 926 / 925 / 925, plus deux tests de l’hôte isolé |
| 680–682 | Scénario fictif choisi par l’utilisateur, reprise après retrait du TSV, rejet atomique en fin d’essai, export local de l’hôte. | [47307964464](https://github.com/Gladius33/SimuMonde/actions/runs/47307964464), 926 / 925 / 925, plus quatre tests de l’hôte isolé |

Pour 682, le checkout réellement testé est
`af83aaf886f56373827daad57ccbd772b813ebbb` ; le [commit fusionné](https://github.com/Gladius33/SimuMonde/commit/500906eb36139f82d162f411b3150d09d1ae8fd2)
porte le même arbre `1e05c61b9b5a05099a42201a6244eb7e0f658f30`.
Les six paliers fictifs documentés ont le même état après reprise,
sur les trois systèmes. Le TSV d’origine n’est plus nécessaire après
initialisation. La CI Linux reconstruit deux fois puis compare les octets
avant d’exporter le kit local temporaire ; les autres systèmes vérifient
l’exécution et la constitution d’une archive temporaire sans diffusion.

Pour 679, l’hôte a compilé hors dépôt les deux SDK de la révision
`c1e1eac1f702d38368c74a6fb93db95f35897ab6`. Le [commit fusionné](https://github.com/Gladius33/SimuMonde/commit/d2ef624ce532e5283fb40fca09a205fc620ed5c2)
porte l’arbre identique `c551e62ca8d51df8a87953da7aa3e1da228ea4ad`. Les bibliothèques restent des feuilles
du graphe Cargo ; seul l’hôte dépend des deux. La reprise et l’exécution
continue donnent les mêmes octets du modèle, pas des reçus identiques
entre parcours. Aucun test de cette ligne ne réalise une remise au destinataire.

Pour 673, le checkout réellement testé est
`57b008952c3e0b2312b2424f2cd97c81e8d4b246` et le commit fusionné
`3719ce763607b16a8da7936e5a3d0798085948bb`. Leur arbre commun est
`7a1177250234ffabb6ab4cc7ec9b7fb3412dcdc7`.

Pour 667, le checkout réellement testé est
`6c46587f95cedac8757b5226387b1459efd3f47f` et le commit fusionné
`3e5b31b3727548076be810e1505fb304c57e2a14`. Ils ont le même arbre
`dac36cc0d0415e40ceac95ee70c7e22259227252`.

Pour 652, le checkout réellement testé est
`85ba66b3edec2964765519c2b12375cf06f133ae` et le commit fusionné
`4046aa64915785c08ae5a2c67cb3c49011541f17`. Ils ont le même arbre
`82e4fd14875b33febcca31bf82e59a4c7878aaa4`. Les preuves des reçus sont
rattachées à la révision construite, pas recopiées au nom d’une autre.
Le tableau compte les tests de l’espace Rust toutes fonctionnalités,
sans répétitions des profils isolés. Le test de terminaison forcée du **fork
apparié historique**, limité à GNU/Linux, explique le test Linux
supplémentaire ; le test d’arrêt de l’écrivain du socle neutre passe
sur les trois systèmes. Les tests Python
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

### Reproduire la comparaison continue fictive

Après vérification de la provenance du binaire installé :

```sh
python3 scripts/verify-p01-inert-continuous-reference.py --binary /chemin/de/confiance/simumonde-medical
```

Le script compare six cas symétriques inventés à une référence RK4
indépendante. Il confronte deux maillages de référence, puis mesure les
écarts des états terminaux sur quatre nombres de sous-pas du moteur natif.
Dans l’essai de développement Linux qui couvre la correction de 665,
les maxima mesurés sont passés de 0,184 L, 7,679 mL et 7,277 unités
inertes à respectivement 0,00409 L, 0,127 mL et 0,125 unité entre
1 et 64 subdivisions. Ces chiffres ne valent que pour ces six cas
et cette révision. Ce ne sont ni des seuils médicaux, ni une borne
d’erreur générale, ni une preuve de convergence.
