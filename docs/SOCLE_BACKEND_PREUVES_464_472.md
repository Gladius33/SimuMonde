# Socle Rust autonome : preuves des itérations 464 à 472

Le paquet testé contient le binaire Rust `simumonde-scenario` et ses données
neutres d’usage. Son graphe Cargo résolu ne contient que `simumonde-core`,
sans dépendance ni fonctionnalité activée. Il ne contient pas les règles
économiques, les modules de domaine ou une interface graphique.

| Itérations | Parcours exécuté |
| --- | --- |
| [464–466](https://github.com/Gladius33/SimuMonde/pull/201) | Sections d’extension à schémas explicites ; lot d’avancement atomique ; compilation isolée puis exécution d’un paquet extrait sur GNU/Linux. |
| [467–469](https://github.com/Gladius33/SimuMonde/pull/202) | Phase atomique entre composants neutres, bifurcation sans écrasement, paquet natif extrait et repris sur GNU/Linux x86_64, Windows x86_64 et macOS arm64. La reproductibilité de l’archive est testée à partir d’un même exécutable, pas entre plateformes ou compilateurs. |
| [470–472](https://github.com/Gladius33/SimuMonde/pull/203) | Consommateur externe réellement construit dans un espace distinct et seul lien `consumer → simumonde-core` ; conversion explicite de schéma vers un nouveau fichier ; commande de vérification sans écriture. Le scénario du consommateur séparé donne exactement les mêmes octets après reprise qu’en continu. |

Ces preuves complètent les contrôles d’isolation et de reprise. Elles ne
valident pas automatiquement les jalons historiques, ne retranchent pas les
parcours non portés du référentiel et ne font pas avancer P01 ou P02. Le
checkpoint n’est ni authentifié ni garanti face à toute panne électrique.
