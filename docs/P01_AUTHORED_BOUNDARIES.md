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
d’un traitement. La reprise de programme arbitraire n’est pas encore fournie ;
les commandes de reprise historiques de P01 concernent le scénario fixe.
