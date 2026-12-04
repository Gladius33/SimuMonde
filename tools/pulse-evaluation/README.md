# Évaluation isolée de Pulse pour SimuMonde

Ce chemin d’évaluation n’est pas le moteur médical livré. Il ne fait
partie ni du profil par défaut ni du socle neutre. Il ne contient pas de
moteur externe, de binaire, de données personnelles, de coefficients
cliniques ou de fichiers de modèles tiers.

Candidat : [Pulse Physiology Engine 4.4.0](https://pulse.kitware.com/_docs.html),
[tag officiel `REL_4_4_0`](https://gitlab.kitware.com/physiology/engine/-/tree/REL_4_4_0),
révision `5e29e5b13710a08cec90874be7d36ecb192ebcda`. Le moteur
C++ calcule les observations et possède l’unique état physiologique.
SimuMonde n’écrit pas de nouveaux paramètres de physiologie à sa place.
Consulter les fichiers LICENSE et NOTICE du moteur et les droits des
données avant toute réutilisation/distribution. Le lien du candidat ne
sélectionne pas une licence pour SimuMonde.

Installer et vérifier Pulse séparément selon sa documentation, avec
CMake 3.31 ou supérieur pour cette source. Le répertoire désigné par
`PULSE_INSTALL` doit contenir sa configuration CMake et un jeu de données
synthétiques généré à partir de la **même révision** par les outils
officiels. Un nom de paquet similaire dans un registre n’est pas une
preuve de provenance. Ne pas mélanger états sérialisés et versions.

~~~sh
cmake -S tools/pulse-evaluation/native -B build-pulse-probe \
  -DCMAKE_PREFIX_PATH="$PULSE_INSTALL"
cmake --build build-pulse-probe
~~~

`pulse-profile-probe` reçoit le chemin des données, le profil (sexe du
modèle, âge, taille, masse), le stimulus synthétique, son intensité et la
durée comme paramètres. Les seules actions de cette sonde sont `none`,
`exercise` et `acute-stress`. Aucun cas patient n’est codé en dur.
Les limites servent à l’essai reproductible, pas à l’éligibilité d’un
patient. Le candidat calcule deux signaux physiologiques et vérifie une
reprise en mémoire à la tolérance de la sonde. Il refuse les entrées hors
contrat et ne déduit pas de maladie ni de traitement. Aucune validité
clinique ou pédagogique n’est revendiquée par ce test de connexion.

Le contrat médical attendu demeure une API commune aux modèles
pris en charge, avec profils, conditions et interventions fournis en
entrée. Un fournisseur doit pouvoir déclarer explicitement qu’une
capacité manque ; ce qui n’est pas modélisé ne doit jamais être simulé
par une valeur fictive de remplacement. BioGears serait un comparateur
technique potentiel, pas un deuxième propriétaire du même état ;
un composant pharmacologique spécialisé demanderait un contrat et une
validation séparés.

L’API Rust d’évaluation est une crate séparée et sans dépendances. Elle
n’embarque pas Pulse, ne modifie pas les fonctionnalités du paquet par
défaut et met le moteur dans un processus distinct. Le chemin du binaire
et celui des données proviennent de la configuration de l’opérateur,
pas des données du patient.

~~~sh
cargo build --manifest-path tools/pulse-evaluation/api/Cargo.toml --locked
cargo test --manifest-path tools/pulse-evaluation/api/Cargo.toml --locked
~~~

Cette bibliothèque reçoit des paramètres typés, vérifie le fournisseur
et contrôle une sortie bornée. En cas d’échec elle n’invente pas de
courbe et ne bascule pas vers le démonstrateur P01.
