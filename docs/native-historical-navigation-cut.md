# Reprendre la navigation native depuis un v3 base vérifié

Cette projection utilise la géométrie de base v0.4.126 et l'unique
propriétaire Rust `NavigationSession`. Les positions, destinations,
trajets en cours, fermetures, limites, demandes FIFO et temps
simulés partagent un checkpoint. Le solde, les services, les
décisions autonomes, l'état social ou clinique et les reçus
historiques ne sont pas importés.

~~~sh
cargo build --locked --offline --release -p simumonde-agents --no-default-features \
  --features navigation --bin simumonde-historical-navigation
python3 scripts/migrate-pinned-legacy-navigation.py frozen.json \
  --known-layout v0.4.126-base --source-sha256 TRUSTED_SHA256 \
  --publish navigation.bin --native-bin target/release/simumonde-historical-navigation \
  --native-sha256 TRUSTED_NATIVE_SHA256
target/release/simumonde-historical-navigation status navigation.bin
target/release/simumonde-historical-navigation advance navigation.bin operation-test-0001 100
~~~

Sans les trois options de publication, la commande ne produit que
la projection TSV contrôlée sur stdout. Une paire v3 gelée vérifiée
utilise `--capture-pins` et `--legacy-journal` à la place du hash nu,
avec les preuves de compaction explicites lorsque nécessaires.
La source n'est jamais modifiée. La destination neuve est publiée
seulement après réouverture et vérification, avec le binaire Linux
épinglé. Les entrées invalides ne produisent pas de publication.

Le profil refuse les layouts non déclarés, les effets de mods ou
suspensions reconnues, les identifiants non consécutifs, les reçus
historiques, les routes invalides et les vitesses autres que
0,25, 0,5, 1, 2, 4 ou 8. La pause et le libellé de météo sont conservés dans
le contrat natif ; la météo n'est pas une règle de déplacement.
La dette murale démarre à zéro, pas le compteur historique des pas.
Les ordres natifs utilisent leurs propres reçus. Une relance avec
la même clé et les mêmes arguments ne refait pas le trajet.

Le scénario comparatif utilise une vraie capture de l'archive
épinglée : un trajet routier déjà planifié, une fermeture et une
attente apparaissent ensemble après réouverture. Le checkpoint
issu de la paire et celui issu de la copie nue contrôlée sont
identiques et progressent à l'identique. La parité du World
historique après les pas suivants reste hors de ce périmètre.

`backup FILE DESTINATION` vérifie le profil publié et la fenêtre
de reçus, puis copie les octets déjà validés sous un nom neuf.
La copie peut reprendre seule et rejoue les anciens reçus encore
retenus sans refaire de pas. La source ne change pas. Cela ne
transforme pas un fichier intermédiaire en état publié et ne
déduit aucune garantie contre une coupure d'alimentation.

## Variante géographique Est

La variante de référence avec extension Est est déclarée par
`--known-layout v0.4.126-east`. Elle exige son marqueur historique
unique et utilise uniquement le rectangle supplémentaire et sa
file. Les valeurs de comptes, les stocks, les échanges et les
autres règles liées au lieu ne sont ni extraits ni publiés.
Un v3 sans ce marqueur ne peut pas être traité comme Est ; un v3
Est n'est pas accepté comme Base. Les mods et les suspensions ne
sont pas transposés. Le binaire rouvre l'état publié seulement
s'il correspond exactement à l'une de ces deux géométries natives.

## Fermer ou rouvrir une admission dans le checkpoint natif

`admission-capacity base navigation.bin capacity-close-0001 market 0`
ferme uniquement l'admission du lieu et vide sa file, sans téléporter ses
occupants, faire progresser l'horloge ni importer de règle économique. Un
plafond non nul avec une nouvelle clé rouvre l'admission dans la limite de la
place disponible. Le résultat et la capacité sont écrits ensemble. Rejouer
la clé de fermeture après réouverture renvoie le reçu d'origine sans refermer
le lieu. Réutiliser la clé avec un plafond différent est refusé.

Le reçu et son lien au lieu et au plafond sont contrôlés à la réouverture
du checkpoint natif. L'ancien transport HTTP, ses jetons et le journal JS
ne sont pas portés par cette commande locale.

## Conserver une vitesse historique lente

Les captures v3 épinglées à 0,25× et 0,5× conservent leur rythme sans
arrondi au démarrage ou à la reprise. La commande locale
`speed base navigation.bin navigation-speed-0001 0.5` change le multiplicateur
et sauvegarde son reçu sans faire avancer le moteur. Pour une entrée de
100 ms à partir d'une dette nulle, la mobilité exécute un pas de 0,3 s ou
0,6 s simulée, selon le rythme actif. Rejouer le reçu d'un ancien changement
ne remet pas cette ancienne vitesse. Une autre valeur fractionnaire est
explicitement refusée dans cette projection, même si l'ancien serveur
l'accepte. Le transport HTTP et le monde historique complet ne sont pas
reproduits. Les anciennes vitesses entières gardent leur encodage natif ;
un ancien lecteur peut refuser les nouveaux codes.

## Lier la revue de migration aux octets historiques

`--preflight-exact-source` produit le plan normal et les empreintes des
octets historiques vérifiés, sans publier. Une source isolée fournit
l'empreinte du fichier. Une capture gelée fournit les empreintes du
checkpoint, du journal, du résultat matérialisé et des preuves de compaction
effectivement requises. Aucun chemin ou contenu du monde n'est imprimé.

Après revue, passer le SHA-256 exact de ce rapport avec
`--expect-source-plan-sha256` à `--publish` ou `--verify-existing`. Une autre
capture n'est pas acceptée, même si sa projection de navigation est
identique et ses empreintes sont légitimes. Les options non liées
`--preflight` et `--expect-plan-sha256` gardent leur portée d'origine :
elles ne vérifient que l'équivalence de projection et du récepteur.
Cela ne signe pas la source et ne prouve pas sa filiation.
