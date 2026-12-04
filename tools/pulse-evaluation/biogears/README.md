# Évaluation séparée de BioGears 8.2.0

Cette sonde ne partage ni les états ni les fichiers d’un autre moteur.
Elle ne reproduit aucun cas de patient et n’est pas un simulateur
clinique livré. Son seul périmètre est le contrôle technique de deux
scénarios génériques, témoin et exercice fictif.

Publication épinglée : [BioGears 8.2.0](https://github.com/BioGearsEngine/core/releases/tag/8.2.0),
tag source pointant vers `c5227b63888a7b600087f6aeff7c5649d9b7e8f9`.
La bibliothèque du binaire officiel annonce `8.2.0+1` et `4195c28b` ;
les deux identités sont contrôlées sans assimiler le build au commit du tag.
L’archive Linux officielle
utilisée pour cet essai a donné le SHA-256
`572005fd1114361569d658f14d07b8193db6bba5a6711c4cf1f2d6d387cebc15`.
Cette empreinte observée n’est pas une signature de l’éditeur. Ni moteur,
ni archive, ni données tierces ne sont inclus dans SimuMonde. Consulter
les notices d’amont avant toute redistribution.

Sous Linux, après extraction isolée de l’archive vérifiée, fournir le
chemin absolu du SDK et compiler avec un compilateur C++20 :

~~~sh
g++ -std=c++20 -O2 -Wall -Wextra -Werror -isystem "$BG_SDK/include" \
  tools/pulse-evaluation/biogears/profile_probe.cpp -L"$BG_SDK/lib" \
  -Wl,-rpath,"$BG_SDK/lib" -Wl,-rpath-link,"$BG_SDK/lib" \
  -lbiogears -lbiogears_io -lbiogears_cdm -o "$PROBE"
~~~

Le binaire direct prend `sex_model age_years height_m weight_kg action
normalized_level seconds`. Le moteur amont écrit un journal technique :
lancer chaque essai dans son propre répertoire vide et ne pas lui
fournir de dossiers contenant des données personnelles. Le binaire
vérifie la version annoncée par la bibliothèque liée et refuse toute
action en dehors de `none` et `exercise`. Aucun état de reprise ne
circule dans ce protocole.
