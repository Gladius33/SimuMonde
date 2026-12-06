# Évaluation séparée de BioGears 8.2.0

Cette sonde ne partage ni les états ni les fichiers d’un autre moteur.
Elle ne reproduit aucun cas de patient et n’est pas un simulateur
clinique livré. Son seul périmètre est le contrôle technique de deux
scénarios génériques, témoin et exercice fictif.

Publication épinglée : [BioGears 8.2.0](https://github.com/BioGearsEngine/core/releases/tag/8.2.0),
tag source pointant vers `c5227b63888a7b600087f6aeff7c5649d9b7e8f9`.
La bibliothèque du binaire officiel annonce `8.2.0+1` et `4195c28b` ;
ce préfixe correspond à [ce commit amont](https://github.com/BioGearsEngine/core/commit/4195c28b3eef08b6ae89ab4e873f620b0f9da7a7),
distinct du commit du tag. La sonde contrôle ces deux champs.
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

### Contrôle de la connexion Rust

Après compilation de la sonde, la commande suivante vérifie deux
profils fictifs et chacun des deux scénarios, directement puis via
Rust. Elle n’utilise aucun état Pulse. Si le linker ne résout pas les
bibliothèques indirectes, définir `LD_LIBRARY_PATH` pour ce seul essai.

~~~sh
LD_LIBRARY_PATH="$BG_SDK/lib" python3 tools/pulse-evaluation/biogears/verify.py "$PROBE" "$RUST_PROBE"
~~~

Le choix de l’adaptateur est explicite : préfixer l’appel de simulation
avec `biogears` et substituer au dossier de données Pulse un répertoire
de travail dédié, sous contrôle de l’opérateur. Les sous-répertoires
temporaires sont créés par exécution ; ne pas choisir comme racine
un dossier auquel des processus non fiables peuvent écrire.
`capabilities biogears-8.2.0` affiche le contrat sans démarrer le moteur.
`replay-not-tested` avec champs absents signifie que la reprise n’a
pas été examinée, pas qu’elle a réussi avec un écart nul. Comparer les
deux fournisseurs ne valide scientifiquement ni l’un ni l’autre.

Résultat de référence Linux, 4 décembre 2026 : deux profils fictifs,
quatre branches. Les six champs numériques concordent entre l’appel
natif et Rust sur chaque branche ; le temps a avancé de dix secondes.
L’exercice modifie au moins une des deux observations suivies dans
chacun des profils de cet essai. Une action inconnue est refusée avant
tout démarrage. Aucun écart de reprise n’est déclaré puisque la reprise
n'a pas été essayée ; aucune comparaison clinique avec Pulse.

### Trajectoire fictive d’exercice borné

`simumonde-synthetic-exercise-course-v1` est une requête sélectionnant
explicitement BioGears. Après la ligne `profile`, la ligne
`exercise<TAB>début_ms<TAB>fin_ms<TAB>fraction_modèle` déclare une fenêtre.
Les échantillons comprennent le temps zéro, les deux limites et au moins
un point après l’arrêt. À chaque limite, la mesure précède la commande.
Le témoin sans action et la branche avec exercice proviennent de deux
exécutions du moteur, sans partage d’état. Les résultats incluent la
fréquence cardiaque, la fréquence respiratoire et la pression artérielle
moyenne. Arrêter la commande ne remet pas l’état à zéro et n’implique
pas un retour à l’équilibre. C’est une expérience de simulation fictive,
pas un conseil d’exercice ou un test validé sur patients.
[Documentation de la physiologie d’effort de BioGears](https://biogearsengine.com/documentation/_energy_methodology.html).


### Grille respiratoire fictive au repos

Avec `request-stdin run biogears-8.2.0 NATIVE WORK_ROOT`, le même
document `simumonde-synthetic-quiet-respiratory-grid-v1` (ou son
enveloppe neutre) peut être exécuté par BioGears ou par Pulse, choisi
explicitement. La posture doit rester `unspecified`, et la grille va
de 0 à 120 s par multiples de 20 ms, avec 3 à 13 observations.
La fréquence, le volume courant et leur produit calculé sont des
sorties instantanées du modèle, pas des mesures de spirométrie ni des
résultats cliniques. Aucun état de patient ni aucune action n'est partagé.
BioGears utilise un sous-répertoire privé par exécution. Le contrôle
`study-check-stdin biogears-8.2.0 NATIVE WORK_ROOT` vérifie l'identité
du pilote installé et ses limites sans démarrer de simulation.

Sur Linux, utiliser `biogears/verify-quiet-grid.py --help` pour comparer
les lignes Rust aux lignes natives exactes pour deux profils fictifs,
avec les trois binaires locaux vérifiés par leur empreinte. Les sorties
ne sont comparées bit à bit qu'à l'intérieur d'un même fournisseur ;
d'éventuels écarts entre modèles n'établissent ni supériorité ni
validation clinique. Les moteurs et leurs données ne sont pas inclus.
