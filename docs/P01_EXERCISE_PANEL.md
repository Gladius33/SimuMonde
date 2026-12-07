# P01 : comparer deux contrôles fictifs dans deux profils d’entrée

Le contrat ci-dessous réutilise le même moteur natif explicitement choisi,
Pulse 4.4.0 **ou** BioGears 8.2.0, pour les quatre couples profil/contrôle.
L'API Rust contrôle deux fois le témoin indépendant de chaque profil :
aucun résultat n'est émis si les deux témoins diffèrent, même tardivement.
Chaque écart est calculé par rapport au témoin du même profil, jamais à un
autre modèle ou profil. Il n'y a pas de moyenne entre personnes, de dose,
de diagnostic, de conseil d'effort ni d'inférence de traitement.

Exemple de document (champs séparés par des tabulations) :

```text
simumonde-fictional-study-router-v1
engine	pulse-4.4.0

simumonde-fictional-exercise-panel-v1
engine	pulse-4.4.0
subject	plum	male	37	1.81	78
subject	lavender	female	48	1.68	65
window-ms	1000	5000
level	0.09
level	0.25
sample-ms	0
sample-ms	1000
sample-ms	4000
sample-ms	5000
sample-ms	10000
```

`local-study-check-stdin < panel.tsv` valide les quatre entrées sans
démarrer d'exécutable. Pour lancer, utiliser
`local-study-run-stdin NATIVE_PROBE OPERATOR_ROOT < panel.tsv` avec deux
chemins absolus de l'opérateur. Pour BioGears, indiquer
`biogears-8.2.0` aux deux lignes `engine` et fournir son propre pilote et
répertoire de travail. Un autre moteur n'est jamais essayé en repli.
La numérotation des lignes `sample` suit l'ordre d'entrée ; les
observations aux limites précèdent l'application ou le retrait du
contrôle. Les trois grandeurs sont les observations des moteurs, pas une
validation par des mesures externes. Aucun moteur ou actif tiers inclus.
