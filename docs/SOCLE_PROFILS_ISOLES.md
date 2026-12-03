# Profils exécutables du socle

Ce contrôle accompagne M02-03 dans le registre d'acceptation. Il porte
sur les composants autonomes effectivement exposés ici, pas sur les
produits P01–P09 à venir. Les scénarios **composés** activent les profils
dont ils ont besoin ; ils ne changent pas les dépendances des profils
autonomes.

| Profil vérifié | Sélection Cargo | Entrée réellement exercée |
| --- | --- | --- |
| Socle seul | `simumonde-core --no-default-features` | `simumonde-scenario` : scénario, trace causale et reprise |
| Besoins de jeu historiques seuls | `simumonde-legacy-needs --no-default-features` | `simumonde-gameplay-needs` : historique de référence et checkpoint |
| Mobilité seule | agents, `navigation` | processus HTTP local de navigation, reprise native |
| Projection économique seule | agents, `economy` | validation native de l’entrée économique v3 |
| Visites sociales | agents, `navigation,behavior,social` | fichier et reprise de deux visites historiques ; ni économie, ni besoins |

La qualification utilise un répertoire Cargo distinct par profil sur
Linux, Windows et macOS. Sur Linux, la CI vérifie aussi le graphe réel
des dépendances et exécute les petits paquets du socle et des besoins
historiques après extraction. Les paquets sont reproductibles à binaires
égaux ; les limites de chaque outil, plateforme et format sont indiquées
dans ses instructions. Les scores historiques sont de simples valeurs
de jeu, pas de la physiologie médicale. Aucun de ces profils ne
constitue P01 ni ne fait entrer l'économie dans les dépendances de P01.
