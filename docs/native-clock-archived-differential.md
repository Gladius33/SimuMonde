# Vérifier le cœur d’horloge Rust contre l’horloge archivée

L’horloge neutre Rust s’exécute sans interface, World, économie ni dépendance
à un module. Son diagnostic `inspect-absolute` simule une petite liste
de timestamps absolus **en mémoire**. Il ne crée ni ne modifie de fichier
de sauvegarde et ne consulte pas l’heure murale pour les résultats.
Les métriques variables de durée réelle de callback sont exclues.

```sh
cargo build --locked --offline --release -p simumonde-core --no-default-features --bin simumonde-clock
printf 'advance\t0\nadvance\t5000\nadvance\t5025\n' |
  target/release/simumonde-clock inspect-absolute 100 3 1000 1200
```

Entrée UTF-8 ASCII, une ligne `advance`, `pause`, `freeze` ou `reset`
suivie d’une tabulation puis un timestamp positif ou nul en millisecondes.
Les quatre arguments sont le pas, le nombre maximal de pas par réveil
(un entier entre 1 et 64), la borne d’intervalle et la limite de dette.
Le diagnostic accepte au plus 1 024 lignes et 64 Kio. Une entrée
invalide ne produit aucune ligne, même si les premières étaient valides.
Dans ce diagnostic, `pause` et `freeze` effacent la dette comme
l’ancien ordonnanceur en mémoire ; ce n’est **pas** un changement au
contrat du moteur persistant.

## Confrontation avec le vrai artefact de référence

Avec Node.js 24 et le ZIP privé v0.4.126, conservé hors dépôt :

```sh
python3 scripts/verify-archived-clock-differential.py \
  --archive /chemin/de/confiance/SimuMonde-v0.4.126.zip \
  --binary target/release/simumonde-clock
```

Le contrôle exige l’empreinte de l’archive de référence avant d’en lire
le module. Il charge uniquement l’horloge JavaScript isolée dans un dossier
temporaire. Le module est lui-même contrôlé par empreinte avant son
chargement, sans démarrer le World, un serveur ou un navigateur, puis
compare chaque ligne aux compteurs du binaire Rust natif. Le rapport
distingue les cas 246 (cadence irrégulière), 247 (rattrapage borné),
248 (pause, gel et réinitialisation) et 249 (cadences équivalentes). La
preuve 249 ne compare **que les compteurs d’horloge**, pas les états
des populations historiques. Chaque trajectoire a sa propre empreinte.
Aucun contenu de l’archive n’est écrit dans le dépôt ou le rapport.

## Ce que couvre le rapprochement

Les trois tests JavaScript originaux 246, 247 et 248 de l’archive pinée
ont aussi été exécutés directement sous Node.js 24 : trois réussites.
Ils portent uniquement sur l’ordonnanceur et ses callbacks. Les traces
Rust confrontées au module original couvrent exactement leurs entrées,
les lots de pas, la cumulation des callbacks et la dette, jusqu’au
recalage et à la réinitialisation. Ils sont donc **vérifiés dans leur
périmètre d’horloge en mémoire**. En revanche, le cas 249 reste partiel :
le test historique compare également deux états complets du World.

La [CI 47321607519](https://github.com/Gladius33/SimuMonde/actions/runs/47321607519)
a vérifié le binaire et les tests Rust du
[lot fusionné 691](https://github.com/Gladius33/SimuMonde/commit/9773fe5884c2d7d2f326ff2b6758350c5ebd72b4).
La preuve locale de comparaison est composée de 317 lignes de compteurs
identiques et porte l’empreinte de synthèse
`5de6adeee9e1982393775325b1ee6b2baea20502a8c6352172808f8ad0acc2e5`.
Cette vérification ne clôt pas M07-01. En particulier,
les traces de l’horloge ne prouvent ni l’équivalence d’un World, ni le
portage du protocole HTTP, ni la migration d’une sauvegarde. La CI du dépôt
teste le diagnostic Rust et le rejet d’entrées invalides sans l’archive
privée ; la comparaison de référence n’est revendiquée que lorsqu’elle
a effectivement été exécutée.
