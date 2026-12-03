# Socle commun : état des preuves antérieures au recentrage backend

Le registre chronologique correspond à la dernière itération fusionnée, 463.
Il ne s'agit pas d'une qualification V1. Le référentiel en vigueur reste à
17/28 pour le socle, 0/12 pour P01 et 17/89 au total.

| Lot fusionné | Résultat et périmètre |
| --- | --- |
| [452–454](https://github.com/Gladius33/SimuMonde/pull/196) | Commande de fermeture administrative du volet travail Est ; vérification d'installation Linux à partir d'une empreinte ; trames d'observation clairsemées avec resynchronisation explicite. |
| [455–457](https://github.com/Gladius33/SimuMonde/pull/197) | Témoin de recrutement Est et réserve salariale avant achat ; plan de désinstallation qui ne supprime aucun fichier ; observateur en lecture seule. |
| [458–460](https://github.com/Gladius33/SimuMonde/pull/199) | Témoin de fermeture physique et reprise de deux files ; test d'arrêt et reprise du paquet extrait sous GNU/Linux ; confirmation d'un pas sans rejouer la commande. |
| [461–463](https://github.com/Gladius33/SimuMonde/pull/200) | Témoin de redirection Est–Centre avec une seule transaction, service alimentaire borné indexé et aperçu agricole sans activation d'un mod. |

[CI exacte du lot 461–463](https://github.com/Gladius33/SimuMonde/actions/runs/47160019823) :
520 tests Rust sur GNU/Linux et 519 sur Windows et macOS. La différence vient
de la sonde d’interruption réelle d’un processus d’écriture sur GNU/Linux.
Le contrôle d’installation du paquet GNU/Linux a exécuté ses sept tests.
Les tests JS d’archive et le référentiel d'acceptation restent distincts.

## Frontière de livraison

Le socle à livrer est le backend Rust générique. Il ne contient pas les règles
de marché, de paie ou de production et doit compiler et fonctionner sans module
Économie. Les expériences économiques ci-dessus sont des témoins historiques ou
des consommateurs optionnels, pas des dépendances du produit socle. Le navigateur
ne sert qu'à vérifier le moteur lorsque nécessaire ; le développement d’interface
n'est pas sur le chemin critique. Le prochain module après le socle est P01,
le médical autonome. Les statuts et dénominateurs du référentiel ne sont pas
modifiés par cette clarification ; tout écart avec les jalons historiques doit
être explicite et ne pas être compté automatiquement.
