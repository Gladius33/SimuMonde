
### Relecture hors ligne d'une comparaison JSON fictive

Après une exécution explicite produite par `local-experiment-json.py run`, conserver
le JSON d'entrée, le reçu JSON et leurs SHA-256 établis par un canal de confiance.
Le vérificateur n'ouvre ni le kit ni les données ou binaires du fournisseur :

```sh
python3 scripts/verify-local-conditioned-receipt.py SCENARIO.json RECU.json \
  --document-sha256 SHA_SCENARIO --record-sha256 SHA_RECU \
  --kit-sha256 SHA_KIT --revision COMMIT_EXACT
```

La commande vérifie l'entrée d'origine, la demande compilée, la cohérence du reçu
avec les références attendues et la grille des observations, dont l'identité des
deux séries jusqu'au premier changement inclus. Elle refuse les pré-vérifications
sans résultat et ne relance aucun moteur. Elle ne prouve ni l'authenticité du reçu
ni l'exécution indépendante, et n'établit aucune validité clinique.

Pour donner accès au vérificateur sans distribuer le dépôt, construire le kit
du routeur avec `--with-study-router --with-receipt-verifier` et transmettre
son SHA-256 par le canal de référence. Le destinataire utilise le
`p01-offline-kit.py extract ... --with-study-router` de la version de confiance,
puis lance le vérificateur inclus dans `scripts/`. Aucun reçu, moteur natif
tiers, fichier de données techniques ou état de patient n'est inclus dans
l'archive. Les anciens kits du routeur restent lisibles ; seul le format v2
déclare et contient le vérificateur.

### Comparaison conditionnée sur deux profils fictifs

Le schéma `simumonde-fictional-conditioned-panel-json-v1` remplace le champ
`profile` de la comparaison conditionnée par deux éléments `subjects`, chacun
portant un `label` et les mêmes champs fictifs. L’horloge, l’état initial
modélisé et les deux programmes d’exercice restent communs. Le routeur
vérifie les deux demandes avec `check-conditioned-panel` sans charger Pulse.
L’action explicite `run-conditioned-panel` demande les mêmes identités du
kit et du fournisseur que `run` et exécute deux comparaisons séparées.
Chaque profil a son propre reçu ; le résultat n’agrège pas leurs valeurs
et ne sort pas si l’une des comparaisons échoue. Cette commande n'accepte
ni données nominatives ni traitement médical.

### Sensibilité de la courbure au choix des animaux source

`audit_growth_policy_influence.py --llc LLC_sc_CCSB.txt --ebos ebos_data_breast.xlsx`
répète le choix de courbure en excluant à chaque fois un animal source
entier. Il mesure ensuite l'erreur chez l'animal écarté et applique chaque
courbure retenue à la même cohorte cible, sans choisir la courbure d'après
les résultats cibles. Les écarts mesurent la sensibilité à ces omissions ;
ils ne constituent pas des intervalles de confiance. Les deux cohortes
animales témoins ont déjà été analysées. Aucun traitement, usage clinique,
choix de modèle dans l'API ni validation prospective n'en découle.
