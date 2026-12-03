# Socle Rust autonome : preuves des itérations 473 à 484

Le décompte ci-dessous réconcilie la chronologie fusionnée. Il ne valide aucun
critère supplémentaire du référentiel V1 et ne change ni les dénominateurs ni
la feuille de route.

| Lot fusionné | Preuves |
| --- | --- |
| [473–475](https://github.com/Gladius33/SimuMonde/pull/204) | Rejeu identifié sans double effet, transaction et rollback exercés depuis le paquet extrait, mesure CPU/RAM du seul moteur neutre sur GNU/Linux. |
| [476–478](https://github.com/Gladius33/SimuMonde/pull/205) | Horloge et sections enregistrées ensemble ; reprise de reçu par un consommateur externe ; prévision sans écriture. |
| [479–481](https://github.com/Gladius33/SimuMonde/pull/206) | Pause et reprise du consommateur horodaté, processus interrompu avant publication, export déterministe du SDK source puis reconstruction hors ligne. |
| [482–484](https://github.com/Gladius33/SimuMonde/pull/207) | Migration explicite préservant l'horloge, consommateur extérieur construit depuis le SDK réellement extrait, contrôle de la paire native + SDK sur Linux avant création du manifeste. |

La [CI exacte 482–484](https://github.com/Gladius33/SimuMonde/actions/runs/47172812124)
a exécuté 559 tests Rust sur GNU/Linux et 558 sur Windows et macOS. Le SDK source
et le consommateur extérieur ont été exécutés sur les trois systèmes. Le
précontrôle complet de la paire livrable reste limité à Linux dans ce lot.
L'interruption testée n'est pas une coupure d'alimentation.

Les projections d'une sauvegarde historique, le moteur économique, un navigateur
et la parité World ne sont pas inclus dans le binaire neutre testé. Les preuves
historiques correspondantes restent distinctes et ne sont pas reclassées ici.
