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

Le producteur construit l'artefact reproductible et vérifie
indépendamment son contenu extrait :

~~~sh
python3 scripts/package-native-historical-navigation.py \
  --native-bin target/release/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256 --target x86_64-unknown-linux-gnu \
  --output-dir dist
python3 scripts/verify-native-historical-navigation-kit.py \
  --native-bin target/release/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256 --target x86_64-unknown-linux-gnu
~~~

La preuve compare deux constructions identiques, valide la liste
fermée des fichiers, puis ouvre dans l'extraction la même source nue
et une paire de référence. Elle vérifie les routes fermées et les
files, leur continuation identique octet pour octet, un reçu rejoué
sans écriture et une copie de secours qui avance indépendamment.
Aucune archive historique privée n'est dans le kit.

Le même binaire accepte aussi `--known-layout v0.4.126-east` lorsque
la source gelée contient son unique marqueur de géométrie. Ce
marqueur ne transfère aucun compte : seules les coordonnées,
la capacité et la file de ce rectangle sont reprises.
