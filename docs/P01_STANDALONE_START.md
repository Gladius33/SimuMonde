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

### Vérifier le client composé avec un autre jeu de bibliothèques GNU

Sous Linux x86-64, le destinataire peut demander le même test du client
composé Core + P01, depuis un ZIP dont il a reçu l'empreinte, en chargeant
des bibliothèques de son choix déjà vérifiées indépendamment :

```sh
python3 -B scripts/receive-p01-external-host.py HOST.zip \
  --expect-sha256 SHA_ZIP --expect-revision COMMIT \
  --expect-target x86_64-unknown-linux-gnu --smoke \
  --alternate-gnu-userspace DOSSIER_LOCAL \
  --userspace-manifest MANIFESTE.json --userspace-manifest-sha256 SHA_MANIFESTE
```

Le manifeste ASCII JSON canonique (clés triées, séparateurs `,` et `:` sans
espaces, retour LF final) contient `schema: simumonde-alternate-gnu-userspace-v1`,
`glibc` (par exemple `2.36`) et `members`, dictionnaire des quatre noms
exacts `ld-linux-x86-64.so.2`, `libc.so.6`, `libm.so.6`, `libgcc_s.so.1`
auxquels sont associées leurs empreintes SHA-256. Voici une procédure
facultative de vérification, pas un format de paquet fournisseur. N'exécutez
un chargeur que si sa provenance et celle de ses bibliothèques sont
fiables (par exemple à partir de métadonnées de paquets signées). Le kit
ne fournit, n'installe et ne redistribue aucune de ces bibliothèques.

Le programme copie les seuls fichiers vérifiés dans un espace temporaire,
contrôle la version annoncée et refuse si le chargeur résout ne serait-ce
qu'une des quatre bibliothèques ailleurs. Puis il rejoue le même scénario
fictif à six phases et vérifie l'égalité de l'état terminal après reprise.
Le noyau, le matériel et le processus Python restent ceux de la machine
hôte. Cette preuve ne qualifie ni une distribution complète, ni les
fournisseurs natifs Pulse ou BioGears, ni un usage clinique.

### Entrée progressive dans un réservoir fictif

La commande `simumonde-medical synthetic-reservoir-ramp` lit un document
TSV sur l’entrée standard. Les cinq valeurs de `circuit` indiquent la
pression de référence (mmHg), la compliance (mL/mmHg), la résistance
(mmHg·s/mL), le volume initial (mL) et le débit entrant initial (mL/s).
Chaque `phase` donne sa durée (ms) et son débit entrant final (mL/s). Le
débit varie linéairement entre la borne de départ et celle d’arrivée ; le
début de la phase suivante est égal à la fin de la précédente.

```text
simumonde-synthetic-reservoir-ramp-v1
circuit	0	1	2	2	0
phase	500	2
phase	500	4
phase	1000	0
```

La sortie sépare les volumes cumulés entré et sorti par phase du débit
sortant instantané final. Un programme incomplet ou invalide n’émet
aucune trame. Le calcul est celui d’un circuit fictif passif et isolé ;
les chiffres sont des valeurs de test, pas des paramètres humains, un
traitement, une dose, ou une calibration clinique.

Pour observer le même circuit synthétique entre deux changements de débit,
utiliser `simumonde-medical synthetic-reservoir-ramp-observe 0,250,500 < program.tsv`.
La reprise d'un circuit fictif à une fin de phase s'effectue dans deux
processus distincts, avec le même programme exact :

```sh
simumonde-medical synthetic-reservoir-ramp-save 1 ramp.bin < program.tsv
simumonde-medical synthetic-reservoir-ramp-resume ramp.bin < program.tsv
```

La première commande exige un nouveau chemin et une phase intérieure.
La seconde vérifie la cohérence du préfixe et ne publie que les lignes
postérieures à la sauvegarde, sans modifier le fichier. Le fichier ne
constitue ni une signature ni un modèle médical validé.

La grille est en millisecondes entières, strictement croissante et limitée
à 128 valeurs comprises dans la durée du programme. Chaque ligne restitue
le débit entrant, le volume en réserve et le débit sortant au temps demandé.
Les observations intermédiaires sont calculées sur une copie de l'état de
début de phase : elles ne modifient pas le résultat des phases suivantes.
Ce circuit est un calcul fictif, pas un modèle de patient ou de traitement.

### Deux moteurs, les mêmes cas fictifs, un seul dossier de résultats

`scripts/compare-local-study-providers.py` accepte un document JSON
canonique (clés triées, séparateurs compacts, ASCII avec saut de ligne)
`simumonde-fictional-provider-study-v1`, avec deux à quatre entrées
`cases` contenant chacune `label` et `experiment`. Chaque expérience
suit le document local existant, mais sans `schema` ni `engine`.
Seules les routes communes `shared-exercise-v1` et
`quiet-respiratory-grid-v1` sont admises dans ce mode.

1. `check INPUT --document-sha256 ... --kit ... --kit-sha256 ... --expect-revision ...`
   produit le plan à lire, sans lancer les moteurs.
2. `run` reçoit les mêmes paramètres et `--expect-plan-sha256`, les deux
   sondes locales et leurs empreintes (`--pulse-provider-runtime[-sha256]`,
   `--biogears-provider-runtime[-sha256]`), les données Pulse vérifiées
   (`--pulse-provider-data[-sha256]`) et, si nécessaire, `--biogears-libdir`.
   Les deux fournisseurs sont vérifiés avant le premier calcul.
3. Le résultat aligne les libellés, routes et empreintes des traces et
   conserve les deux jeux de reçus pour examen. Il ne substitue jamais
   un moteur à l'autre et n'émet aucun résultat si un calcul manque.

Pas de fournisseur inclus dans le kit. Pas de partage d'état, de synthèse
numérique entre moteurs ni de conclusion clinique. Une différence de
trace entre moteurs n'établit ni erreur ni supériorité. Ce parcours n'est
pas un moteur de simulation patient ou un comparateur de traitements.

Pour transmettre le client sans le dépôt, construire le kit routeur avec
`--with-study-router --with-provider-study`, puis le vérifier et l'extraire
avec `--with-study-router` et une empreinte obtenue séparément. Cette option
ajoute seulement le script source, ni bibliothèque ni données tierces. Les
kits routeurs antérieurs restent lisibles.

Depuis le dossier extrait, le destinataire peut contrôler une exécution
enregistrée sans kit ZIP, sans moteur et sans accès réseau :

```sh
python3 -B scripts/compare-local-study-providers.py audit input.json \
  --document-sha256 EMPREINTE_INPUT \
  --plan plan.json --plan-sha256 EMPREINTE_PLAN \
  --result result.json --result-sha256 EMPREINTE_RESULT
```

Le contrôle recalcule les associations cas, route et trace des deux jeux
de reçus. Il ne prouve ni l'identité de l'émetteur, ni que les moteurs
ont réellement tourné, ni la validité médicale des résultats.

Pour lire les valeurs enregistrées séparément par moteur, ajouter
`--with-provider-readout` aux options de construction du kit précédent.
Le lecteur ne charge pas le ZIP, ne lance aucun moteur et conserve les
valeurs décimales telles qu'enregistrées, avec les unités et l'horloge
native d'origine :

```sh
python3 -B scripts/read-paired-study-observations.py input.json --case LIBELLÉ \
  --document-sha256 EMPREINTE_INPUT \
  --plan plan.json --plan-sha256 EMPREINTE_PLAN \
  --result result.json --result-sha256 EMPREINTE_RESULT
```

La respiration au repos expose le débit dérivé, le volume courant et
la fréquence. Le modèle d'effort conserve séparément la référence et
l'effort de chaque fournisseur. Les deux moteurs ne sont jamais
combinés, et le lecteur ne calcule aucun effet entre moteurs.

Pour lire tous les cas d'un même reçu dans l'ordre de la demande, remplacer
`--case LIBELLÉ` par `--all-cases`. Les trois fichiers restent épinglés,
le reçu est audité une fois et un cas invalide fait refuser l'ensemble.
`--include-within-provider-differences` ajoute, pour les cas d'effort
fictifs uniquement, les lignes d'écart **effort moins référence pour le
même moteur**. Le lecteur vérifie l'écart contre les deux trajectoires
séparées sur la grille d'origine et conserve le texte numérique vérifié
du reçu. La demande ne calcule aucun écart entre moteurs, ne classe ni
modèle ni traitement et ne valide aucune prédiction clinique.
