# P01 : démarrage du modèle adulte fictif

Décision du 3 décembre 2026 : P01 peut démarrer sur le socle technique
autonome vérifié à l’itération 493. La parité du moteur historique reste
ouverte, suivie séparément et non déclarée acquise. Cette décision porte
sur l’ordre de développement, pas sur la qualification ou le compteur V1.

## Périmètre du premier lot (494–496)

- Un paquet Rust exécutable sans interface, données externes, serveur,
  moteur 3D ou autre module de domaine. Le graphe du paquet est vide ;
  aucun nouvel arc ne part du socle vers P01.
- Entrées actuelles : commande de lecture des capacités, identifiant
  d’un sujet adulte fictif et durées en millisecondes entières.
  Sorties terminal actuelles : registre de capacités versionné et fiche
  d’identification du sujet fictif, sans valeurs cliniques.
  Aucune grandeur physiologique observée ni intervention n’est annoncée.
- Nouveau code et identifiant fictif créés pour le dépôt ; aucun jeu de
  données, dossier patient, code tiers, atlas ou modèle tiers incorporé.
  Aucun changement de licence.
- Pas de décision clinique ni de conclusion médicale, anatomie détaillée,
  patient réel, pathologie, précision physiologique ou validation clinique.

## Choix d’interface, d’unités et de méthode

Le paquet ne requiert pour ce lot aucune résolution d’équation.
Le temps entier borné évite l’arrondi dans le contrat initial ; un pas nul
ou un dépassement ne doivent pas être acceptés. Les paramètres et unités
physiologiques n’entreront qu’avec les premiers modèles et leur dossier.

Le [dossier existant](EXISTING_SOLUTIONS.md#p01-medical-candidate-register--2026-12-01)
recense les moteurs, modèles et solveurs à comparer. Aucun n’est nécessaire
au contrôle des capacités, au type d’identifiant ou aux opérations entières
de ce lot. Ce choix ne tranche ni l’adoption, ni la licence, ni le choix du
solveur pour la physiologie ; comparaison et vérification des droits restent
préalables à leur incorporation. Les contrôles reproductibles de cette tranche
portent sur les bornes, le graphe Cargo et le vrai exécutable, pas sur la
validité d’un modèle.

```sh
cargo +1.100.1 test --locked --offline -p simumonde-medical --no-default-features
cargo +1.100.1 tree --locked --offline -p simumonde-medical --no-default-features --edges normal,build,dev
cargo +1.100.1 run --locked --offline -p simumonde-medical --no-default-features -- capabilities
cargo +1.100.1 run --locked --offline -p simumonde-medical --no-default-features -- fixture
```

## Démonstrateurs indépendants

Le même exécutable propose deux entrées séparées à données fixes et fictives.
La première montre une quantité conservée répartie entre deux compartiments ;
la seconde montre la variation et le bilan signé d’un scalaire. Le format
indique explicitement des unités arbitraires. Ni l’un ni l’autre n’est un
résultat patient, un signal clinique ou une recommandation.

```sh
cargo +1.100.1 run --locked --offline -p simumonde-medical --no-default-features -- demo-circulation
cargo +1.100.1 run --locked --offline -p simumonde-medical --no-default-features -- demo-ventilation
```

Deux autres commandes permettent de tester séparément les modèles passifs
dimensionnés : `passive-respiration` (volume, pression et débit) et
`arterial-reservoir` (pression, stockage et débit). Remplacer le dernier
argument dans l’une des commandes ci-dessus. Chaque trace contient deux
observations d’un exemple construit par une solution analytique et les unités.
Ces fixtures ne décrivent ni un patient, ni un appareil, ni un traitement.

### Scénario passif borné

`passive-scenario` exécute trois fronts imposés sur les modèles passifs,
produit une trace ordonnée avec un sujet fictif et indique les quantités
calculées avec leurs unités. Les étapes confrontent des entrées différentes et
des échanges prescrits ; elles n’infèrent ni réponse physiologique d’un
patient ni conduite à tenir. Deux processus indépendants reproduisent la
même trace sur un même hôte.

### Sauvegarde et reprise du scénario fixe

Depuis une construction locale du binaire, dans un répertoire dont le
système de fichiers accepte les liens durs :

```sh
simumonde-medical passive-save 1 "./exemple état.bin"
simumonde-medical passive-resume "./exemple état.bin"
```

Le choix `1` ou `2` désigne le nombre de pas terminés de la fixture.
La sauvegarde refuse tout chemin préexistant. La reprise vérifie le contenu
du fichier contre le préfixe exact de ce scénario, n’écrit pas dans le
fichier et ne produit que les observations restantes. Cette procédure ne
constitue ni un export de données patient, ni un protocole de durabilité
sur coupure d’alimentation, ni une garantie de portabilité bit à bit
entre hôtes ou bibliothèques flottantes distincts.

La commande `passive-prefix "./exemple état.bin"` rejoue en lecture seule
les observations déjà terminées. En réunissant ce préfixe et les lignes
restantes de la reprise, sans répéter l’en-tête, on retrouve la trace
continue exacte vérifiée entre processus indépendants sur un même hôte.

`calculated-scenario` est une fixture distincte où les sorties des
mécaniques déterminent un transfert de matière fictif. Elle produit une
trace TSV d’équilibre puis de deux changements de gradient, sans
recommandation ou interprétation clinique.

### SDK source autonome

À partir d’une révision Git de confiance et d’un dossier de destination
inexistant :

```sh
REV=$(git rev-parse HEAD)
python3 scripts/package-native-medical-sdk.py export --expect-revision "$REV" --output-dir ./p01-sdk
```

L’archive contient un paquet Cargo indépendant ainsi qu’un exemple d’importer
sa bibliothèque par chemin. La commande `verify` exige la révision Git
complète et les exécutables Rust de confiance, recompile l’archive extraite
hors ligne, compare les reprises du binaire et construit un consommateur Rust
séparé. Le paquet n’inclut aucun autre domaine ni ne confère une licence.
