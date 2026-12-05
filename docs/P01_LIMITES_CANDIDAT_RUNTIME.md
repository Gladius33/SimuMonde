# P01 : capacités du candidat local et limites de livraison

Ce tableau décrit la portée des essais logiciels, pas une nouvelle feuille
de route ni un changement du [registre V1](SUIVI_ITERATIONS.tsv). Le candidat
reste un moteur de scénarios fictifs. Il n'est pas prêt à prédire l'évolution
d'un patient ou à comparer des traitements réels.

| Capacité | Preuve utilisable | Limite actuelle |
| --- | --- | --- |
| Exécution indépendante | Socle Rust sans interface ni économie ; adaptateur médical local séparé. | Cette indépendance ne valide pas les modèles médicaux. |
| Entrées de scénario | Profil fictif et commandes structurées, vérifiés avant de lancer un fournisseur explicitement choisi. | L'âge, le modèle de sexe et les dimensions du scénario ne constituent pas une calibration individuelle. Les entrées non modélisées sont refusées. |
| Physiologie et comparaison | Moteur Pulse natif sur Linux. La comparaison à quatre branches conserve un contrôle et distingue une différence sous effort d'une différence au repos. | Les contrastes sont propres au modèle et à la grille. Les résultats ne démontrent ni une progression arbitraire de maladie ni un effet thérapeutique. |
| Reprise | La variante expérimentale enregistre l'état du cycle d'oxygène et a été éprouvée sur plusieurs profils fictifs. | Les anciens points de reprise conservent des écarts. La variante ne remplace pas le fournisseur de référence, et l'identité de tout l'état n'est pas garantie. |
| Calculateur externe OSP | Résolution d'une équation inerte via un exécutable local et des bibliothèques provisionnées séparément. | Ce n'est pas un modèle pharmacocinétique de patient, ni un modèle de dose, ni un couplage avec Pulse ou BioGears. |
| Remise du logiciel | Kit privé vérifiable sans lancer de moteur tiers, puis essais facultatifs avec un fournisseur local. | Un kit reproductible ne dispense pas de choisir le périmètre, vérifier les droits et contrôler la réception. Aucun actif tiers n'est livré avec ce kit. |

Au bilan, garder séparés les critères techniques suivis depuis le
démonstrateur, les itérations de développement fusionnées, et la maturité
du moteur médical attendu. Un essai en CI sur Windows ou macOS n'est pas
une preuve que le fournisseur C++ natif y a été exécuté.
