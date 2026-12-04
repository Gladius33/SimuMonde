# P01 : programme de sollicitations synthétiques

Le binaire autonome accepte des paliers inventés et mesurés dans les unités du
modèle. Il ne lit aucun dossier patient, ne propose aucune intervention
clinique et ne nécessite ni serveur, ni navigateur, ni module économique.

Créer un fichier TSV ASCII tel que celui-ci. Les séparateurs sont des
tabulations et les décimales utilisent le point.

```tsv
p01-boundary-program-v1
duration_ms	airway_cmh2o	inflow_ml_per_s
1000	0	5.545177444479562
1000	-0.5	5.545177444479562
1000	0.5	5.545177444479562
```

```sh
simumonde-medical authored-run < program.tsv
```

Chaque ligne maintient les deux entrées du modèle pendant sa durée (de 1 à
60 000 ms). Le programme accepte 1 à 128 paliers, au plus 600 000 ms au total
et 32 Kio de texte. Un fichier invalide ou un calcul invalide est rejeté sans
publier de trace partielle. Pour la même entrée, le même binaire redonne la
même trace. La composition tient les volumes de fin de pas pendant l’échange.
Les sorties ne sont ni des constantes vitales mesurées, ni une simulation
d’un traitement.

## Reprendre un programme

```sh
simumonde-medical authored-save 1 state.bin < program.tsv
simumonde-medical authored-resume state.bin < program.tsv
```

La première commande publie le checkpoint après le premier palier et émet
le préfixe. Seule une coupure intermédiaire est acceptée. La seconde commande
exige les octets exacts du même programme, vérifie l’état enregistré en
rejouant le préfixe, puis poursuit depuis l’état effectivement chargé.
Elle n’émet que le suffixe et n’écrit pas dans le checkpoint. Chaque sortie a
son propre en-tête TSV.

Le fichier de destination doit être neuf et placé sur un système de fichiers
prenant en charge les liens physiques. Ne pas traiter le checkpoint comme un
format authentifié ou une promesse de durabilité après coupure de courant.
Aucune reprise entre binaires ou plateformes différents n’est garantie.

## Vue échantillonnée

```sh
simumonde-medical authored-observe 500 air-alveolar-pressure < program.tsv
```

La commande ne montre que la dernière observation terminée avant chaque
instant d’échantillonnage, avec son propre horodatage. Elle n’interpole pas
de données ni n’anticipe le prochain pas. Avant le premier pas terminé, elle
indique `no-source`. Une capacité explicitement absente (par exemple
`oxygen-saturation`) reste `unavailable`, sans valeur, même si le moteur
possède des stocks fictifs. L’horodatage et les valeurs ne sont pas des
lectures cliniques. Une cadence demandant plus de 128 lignes est refusée.
