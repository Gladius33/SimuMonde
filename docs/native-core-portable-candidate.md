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
