# Candidat natif du socle neutre, sans interface ni modules

Cette procédure est distincte du précontrôle Linux du produit historique.
Elle conserve deux artefacts séparés : le programme neutre natif et la
bibliothèque source. Elle n’installe aucun module de domaine et n’effectue
ni publication, ni signature, ni attribution de licence.

Depuis un dépôt de confiance, avec Python 3.12 et le compilateur
Rust 1.100.1 natif, choisir un dossier de sortie **neuf** :

```sh
revision=$(git rev-parse HEAD)
rustc=$(rustup which rustc)
target=$("$rustc" -Vv | sed -n 's/^host: //p')
python3 scripts/build-portable-core-candidate.py --expect-revision "$revision" \
  --expect-target "$target" --rustc "$rustc" --output candidat-neutre
```

Le constructeur vérifie la révision exacte, utilise seulement les sources
déclarées du socle, et réalise deux constructions hors ligne dans des
répertoires distincts. Il publie le dossier **local** seulement si les
archives obtenues sont identiques et si une installation native jetable
avance puis rejoue le programme neutre sans écriture additionnelle. Le
reçu de ce test n’est ni une attestation d’un producteur externe, ni une
mesure sur un autre système. Une empreinte indique des octets précis, pas
des droits ni une garantie de durabilité après panne.

Cibles visées : GNU/Linux x86-64, Windows MSVC x86-64 et macOS ARM64.
Le résultat de vérification vaut pour le compilateur, les outils de lien,
le système, la révision et la cible réellement exercés, pas pour toutes les
variantes possibles. Ne pas mélanger le reçu compilé d’une révision avec
les archives d’une autre, même si leurs arbres Git se ressemblent.

## Contrôle côté destinataire, avant installation

Obtenir séparément d’une source de confiance l’empreinte SHA-256 de
`candidate.json`, la révision Git attendue et la cible native. Depuis une
copie de confiance des scripts, vérifier le dossier reçu sans lancer le
binaire, reconstruire le SDK ni écrire dans le dossier :

```sh
python3 scripts/verify-portable-core-candidate.py candidat-neutre \
  --expect-revision "$revision" --expect-target "$target" \
  --receipt-sha256 "$empreinte_du_recu"
```

Sans dépôt côté destinataire, prendre ces huit fichiers du même **dépôt de
confiance**, et les garder côte à côte : `verify-portable-core-candidate.py`,
`verify-native-core-scenario-bundle.py`, `install-native-core-scenario.py`,
`build-portable-core-candidate.py`, `package-native-core-sdk.py`,
`package-native-core-scenario.py`, `package-native-clock.py` et
`export-native-headless.py`. Le vérificateur charge leurs définitions pour
contrôler le reçu. Il ne lance aucune installation. Ne pas prendre de
scripts dans le dossier reçu. Pour installer le runtime, suivre la recette
distincte ci-dessous avec sa propre copie de confiance des outils.

Le contrôle exige le reçu canonique, les deux archives exactes et leurs
fichiers d’empreintes, la structure canonique du paquet natif ainsi que
l’empreinte et l’en-tête du binaire. Il retourne les empreintes des octets
vérifiés, pas une signature ni un nouveau test de fonctionnement. Pour
installer ensuite dans un préfixe neuf, utiliser l’installateur de
[scénario autonome](native-core-scenario-bundle.md) avec l’empreinte
`runtime_sha256` du résultat. L’option `--smoke` est une exécution
distincte, explicitement demandée. La source SDK est vérifiée ici par
empreinte, pas recompilée ni qualifiée sur cette machine.

### Rejouer le SDK reçu hors ligne, sans le dépôt Git

Après le contrôle statique de la paire, utiliser la valeur `sdk_sha256`
du résultat **vérifié**. Ne jamais prendre le fichier `.sha256` reçu comme
source de confiance. Depuis une copie de confiance de l’outil et avec
Rust 1.100.1 déjà installé :

```sh
python3 package-native-core-sdk.py verify-received /chemin/simumonde-core-sdk-0.1.0.tar \
  --expect-revision "$revision" --sdk-sha256 "$empreinte_sdk_verifiee"
```

La commande compile du code source authentifié par l’empreinte retenue.
Elle ne doit pas servir à exécuter des archives d’origine inconnue. Elle
fait le build dans un répertoire neuf et n'utilise que le SDK extrait
comme dépendance locale. Trois processus distincts sauvegardent deux pas
et 25 ms de dette, retrouvent le reçu exact sans réécriture, refusent un
changement d’entrée sous la même clé, puis atteignent trois pas et une
dette nulle. Le binaire de l’autre archive n’est pas exécuté. Le reçu
décrit un essai du socle neutre sur la machine locale, pas une
qualification du produit ni une autorisation de publication.

### Rejouer les deux artefacts sur le même poste

Pour un essai local des **deux** artefacts, ajouter
`rehearse-portable-core-candidate.py` et `install-native-headless.py`
aux huit scripts de confiance.
Cette commande lance le binaire et compile/exécute un exemple SDK. Ne
l'utiliser qu'avec des archives de confiance, identifiées par le reçu
épinglé indépendamment. Rust 1.100.1 et Python 3.12 sont requis.

```sh
python3 -I -B rehearse-portable-core-candidate.py candidat-neutre \
  --expect-revision "$revision" --expect-target "$target" \
  --receipt-sha256 "$empreinte_du_recu"
```

Le contrôle statique précède toute exécution. Le runtime et le SDK sont
essayés en répertoires temporaires distincts. Les deux doivent obtenir
2 pas et 25 ms de dette pour leur scénario de 125 ms et retrouver leur
reçu sans réécriture après réouverture. Le SDK poursuit jusqu'au troisième
pas. Le runtime exporte aussi une trace causale de deux événements, puis
la trace prolongée à quatre événements. Le SDK relit uniquement les
événements 3 et 4 après comparaison du préfixe et refuse une trace du
même flux dont le préfixe a changé. Il ne réécrit aucune trace. Cet
échange porte sur la trace causale, pas sur les formats de checkpoint. Le résultat
n'atteste que ce poste et cette paire d'archives ; ce n'est ni une
installation permanente, ni une qualification V1, ni une publication.
