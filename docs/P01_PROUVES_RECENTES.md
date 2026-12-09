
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
