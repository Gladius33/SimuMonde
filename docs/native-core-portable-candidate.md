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

Le contrôle exige le reçu canonique, les deux archives exactes et leurs
fichiers d’empreintes, la structure canonique du paquet natif ainsi que
l’empreinte et l’en-tête du binaire. Il retourne les empreintes des octets
vérifiés, pas une signature ni un nouveau test de fonctionnement. Pour
installer ensuite dans un préfixe neuf, utiliser l’installateur de
[scénario autonome](native-core-scenario-bundle.md) avec l’empreinte
`runtime_sha256` du résultat. L’option `--smoke` est une exécution
distincte, explicitement demandée. La source SDK est vérifiée ici par
empreinte, pas recompilée ni qualifiée sur cette machine.
