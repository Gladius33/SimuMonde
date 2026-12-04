# Kit Linux : reprise native d'une navigation historique

Ce kit prend une sauvegarde v3 de la géométrie base déclarée et
conserve dans un seul checkpoint le trajet, les routes fermées,
les demandes d'admission et l'horloge de navigation. Aucun World
complet, export économique, module médical, serveur ou navigateur.

Les commandes ci-dessous s'exécutent depuis l'archive extraite et
vérifiée. Obtenir l'empreinte du kit et celle du binaire par un canal
de confiance, pas en recalculant l'empreinte d'un fichier suspect.

~~~sh
python3 scripts/migrate-pinned-legacy-navigation.py frozen.json \
  --known-layout v0.4.126-base --source-sha256 TRUSTED_SOURCE_SHA256 \
  --publish navigation.bin --native-bin bin/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256
bin/simumonde-historical-navigation status navigation.bin
bin/simumonde-historical-navigation advance navigation.bin operation-test-0001 100
bin/simumonde-historical-navigation backup navigation.bin backup-native.bin
~~~

Pour une paire v3 gelée, remplacer l'empreinte de source nue par
`--legacy-journal frozen.json.journal --capture-pins TRUSTED_CAPTURE.json`.
Utiliser `scripts/audit-legacy-capture.py` pour comparer une capture
à la copie matérialisée. La source nue ne nécessite ni Node ni
compilateur. Le mode journal utilise Node.js 24 et le décodeur inclus.
Une destination déjà occupée, un mod inconnu ou une preuve modifiée
ne peuvent pas publier un checkpoint.

Le kit concerne une seule architecture Linux et exige Python.
Contrôler la compatibilité effective sur son hôte ; l'empreinte
ne prouve ni l'ABI du compilateur ni la provenance. Les fichiers
restent locaux et une sauvegarde n'est pas une garantie contre une
coupure d'alimentation. Utiliser un dossier privé et un seul écrivain.
