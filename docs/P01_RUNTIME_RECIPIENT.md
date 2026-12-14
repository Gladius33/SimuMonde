# Verify and install the P01 runtime without a compiler

The P01 runtime is an offline fictional simulation demonstration, not a
clinical model. The recipient installer requires Python 3.12 and no Rust,
Cargo, Git, or network access. The runtime package must match the actual
recipient platform: Linux GNU, macOS, or Windows MSVC, on x86-64 or ARM64.
A target label does not guarantee support for every OS or system-library
version. Execute the smoke check on the machine that will run it.

Before installing, obtain the expected **archive SHA-256** and full **source
revision** from a separately trusted channel. Do not copy the expected SHA-256
from the archive's adjacent checksum file if both were received from the same
untrusted source. This is digest verification against a supplied trust anchor,
not signature verification or proof of the publisher's identity.

Run from a directory you control. Choose a new output directory; an existing
file, symbolic link, or directory will not be overwritten. Use `python3` below
(`py -3.12` on Windows if applicable).

```sh
python3 scripts/install-p01-runtime.py install <archive.tar> \
  --install-dir p01-local --expect-sha256 <trusted-sha256> \
  --expect-revision <trusted-full-revision>
```

Installation authenticates the archive bytes against the expected digest
before interpreting the tar. Only the canonical four regular-file members
are accepted. The installer checks the manifest, exact source revision and
native target, member checksums and executable checksum. It does not execute
the installed program.

Run the separate acceptance check with the same trusted values:

```sh
python3 scripts/install-p01-runtime.py smoke \
  --install-dir p01-local --expect-sha256 <trusted-sha256> \
  --expect-revision <trusted-full-revision>
```

The check re-verifies the installed bytes against the originally trusted
archive digest before executing a disposable copy. It runs the actual
calculated transfer fixture and checks that both separately saved checkpoints
resume to their exact uninterrupted trace suffix without modifying the
checkpoint. This is local runtime acceptance, not medical validation or a
check of the intended source build. Producers can separately use
`scripts/package-p01-runtime.py verify` for the pinned-source rebuild check.

## Vérifier aussi les chemins récents du démonstrateur

Les outils versionnés ci-dessous s’exécutent **après** la vérification
et l’installation d’un paquet d’une révision qui les prend en charge.
Ils supposent que le binaire et les scripts proviennent d’une source
déjà vérifiée ; ils n’authentifient pas un exécutable inconnu.

```sh
python3 scripts/verify-p01-installed-authored.py --binary p01-local/simumonde-medical
python3 scripts/verify-p01-installed-feedback.py --binary p01-local/simumonde-medical
```

Sous Windows, le nom du binaire finit par `.exe`. Cette qualification
teste les deux coupures du programme fictif, les observations causales,
l’absence explicite de la mesure de saturation et les deux démonstrations
de rétroaction. Les exécutions se font avec des fichiers temporaires, pas
dans le dépôt ni dans les données de l’utilisateur. En CI, le rapport
rattache le binaire effectivement vérifié à l’empreinte de l’archive, à
la révision source et à la cible native. La validation reste limitée aux
cas synthétiques et versions de plateforme exercés ; elle ne vaut ni
publication, ni obligation de compatibilité interversions, ni usage clinique.

### Identifier les capacités de l’exécutable

`simumonde-medical model-capabilities` émet un inventaire versionné,
lisible sans dépendance de domaine. Le code de contrôle historique
`capabilities` reste inchangé pour la détection du binaire. Les sorties qui
n’existent pas, dont la saturation en oxygène, restent distinguées de
celles calculées par les modèles passifs. Une simulation déclarée
disponible ne constitue pas un usage médical autorisé.

Le script `verify-p01-installed-trigger.py` vérifie, sur l’exécutable
dont l’empreinte a déjà été vérifiée, la trajectoire après un déclenchement
et ses deux reprises exactes, avant et après le seul palier modifié.
Le contrôle natif consigne également le numéro de format, le périmètre et
l’identité du binaire ayant réellement exécuté le test.

`simumonde-medical synthetic-joint-budget` exécute quatre phases fictives de
durées inégales. La sortie indique, en mL, l’entrée effective, la variation
du stock, la décharge intégrée et le résidu de conservation. La décharge
est recalculée par intégration de la loi du réservoir à partir de son état
initial et du débit tenu, sans lire le stock final. Cette vérification
numérique du même modèle n’est ni une mesure ni une validation physiologique.
Le couplage n’utilise que l’observation achevée à la frontière précédente.

Les composants de ce scénario exposent aussi une reprise dans le SDK Rust :
`SyntheticCardiorespiratory::save_new_checkpoint` et `load_checkpoint`.
Le fichier V1 (104 octets, en-tête `SMJCPV01`) conserve l’horloge commune,
les paramètres et excursions des deux compartiments respiratoires, ainsi
que la configuration et le stock du réservoir. Le débit tenu et la loi
de couplage des phases futures restent à fournir par l’appelant. Le fichier
n’est ni signé ni une preuve de l’historique ; une reprise depuis un
fichier de confiance n’est pas une garantie de durabilité après panne.
L’écriture n’écrase jamais un fichier existant et exige un système de
fichiers qui accepte les liens physiques.

`simumonde-medical shared-pressure-fixture` compare deux chambres
mécaniques fictives, à pression extérieure commune imposée. L’air répond
à la différence entre pression d’entrée et pression extérieure. Côté
liquide, cette même pression s’ajoute à la pression produite par le stock
de la chambre et modifie physiquement ses débits. Ce n’est ni une mesure
de pression pleurale ni une simulation circulatoire complète. La pression
est une entrée du scénario, pas une estimation ni une valeur clinique.

Pour le parcours fixe des quatre paliers, le binaire installé peut écrire
un point de reprise, puis poursuivre dans un nouveau processus :

```text
simumonde-medical synthetic-joint-budget
simumonde-medical synthetic-joint-budget-save 2 point.bin
simumonde-medical synthetic-joint-budget-resume point.bin
```

Le numéro de coupure accepté est 1, 2 ou 3. La première commande affiche
quatre lignes de résultats ; les deux suivantes donnent le préfixe et
le suffixe, chacun avec son en-tête. Le préfixe est vérifié sur l’état
binaire attendu du scénario fixe. La reprise n’écrit pas dans le fichier.

`simumonde-medical shared-pressure-run < program.tsv` exécute un essai
hors ligne avec les mêmes composants mécaniques fictifs. L’auteur choisit
des paliers de pression en Pa sur une référence commune, sans données
patient ni paramètres cliniques. Le TSV commence par
`p01-shared-pressure-program-v1` puis ces cinq colonnes, séparées par une
tabulation : `duration_ms`, `external_pa`, `airway_pa`, `liquid_source_pa`,
`liquid_sink_pa`. La limite est de 128 paliers et dix minutes simulées.
La trace indique les pressions effectivement imposées, les stocks,
les flux intégrés signés et le résidu du volume. Un programme irréalisable
est rejeté entièrement sans écrire de trace partielle.

`simumonde-medical closed-shared-pressure` applique puis relâche une
pression commune à l’air et à l’une de deux chambres liquidiennes fermées.
Le stock total reste 200 mL dans le cas de banc ; le sens de transfert
s’inverse quand la charge est retirée. Ce sont deux chambres passives
sans pompe ni anatomie, pas un appareil ni une simulation circulatoire
clinique. La pression de la phase est imposée, non estimée.

`simumonde-medical closed-shared-pressure-cycle` calcule l’état
périodique de départ pour deux phases imposées et exécute deux cycles.
Les deux régions d’air ont des temps de réponse distincts ; les deux
chambres liquides restent fermées. Le retour des stocks et excursions
en fin de cycle est contrôlé numériquement. Cette initialisation
mathématique ne représente pas un patient stabilisé.

`simumonde-medical chest-wall-closed-fixture` montre une pression
interne dérivée des excursions aériennes et d’une paroi compliante.
Le liquide reçoit cette pression au début de la phase et la conserve
jusqu’au pas suivant. La trace distingue donc la pression de début,
celle de fin et celle réellement transmise. L’intégration est d’ordre
un et le couplage n’a pas de retour liquide vers l’air. C’est une
description mécanique simplifiée, sans tissu, pompe, gaz du sang,
diagnostic, ou valeurs cliniques.

`simumonde-medical chest-wall-resolution-fixture` compare 2, 10 et 50
sous-pas pour une même phase synthétique. La solution analytique de
référence utilise un signal mécanique continu et ne réutilise pas les pas
de simulation. Les écarts affichés concernent seulement ce cas de banc.
Le SDK permet également de comparer deux résolutions sous un budget fixé
et de refuser un état dont l’écart mesuré dépasse ce budget ; ce n’est
pas une borne générale de l’erreur ni une validation physiologique.

`simumonde-medical closed-return-fixture` ajoute une voie de retour
imposée à la paire fermée. Il distingue le débit passif, le retour
de fluide et le changement net des deux stocks. À l’équilibre de banc,
deux flux non nuls s’annulent et les stocks restent constants. La
pression de paroi échantillonnée les déséquilibre au pas suivant.
La commande n’imite ni un cœur ni un appareil médical.

`simumonde-medical chest-wall-reciprocal-fixture` compare le couplage
à sens unique à une enceinte dont le volume comprend la part liquide.
La variation du volume liquide est convertie de mL en L et entre
directement dans la compliance de la paroi. À chaque phase, les deux
modèles n’utilisent que les états déjà calculés pour l’autre modèle.
Ce couplage mécanique de banc ne garantit pas la conservation de
l’énergie et ne fournit ni modèle d’organe ni observation clinique.

`simumonde-medical reciprocal-wall-run < program.tsv` exécute un essai
synthétique programmé. Le fichier TSV commence par
`p01-reciprocal-program-v1`, suivi des colonnes `duration_ms`,
`airway_cmh2o`, `muscle_cmh2o`, `external_b_pa`, `return_ml_per_s`.
Le retour est le débit imposé d’un modèle mécanique fermé, pas le réglage
d’un appareil. La trace distingue les paliers imposés, le volume occupé
au départ, la pression transmise, les stocks, les flux et le transfert net.
Un pas tardif irréalisable ne laisse apparaître aucun préfixe de trace.

Le SDK du modèle réciproque expose `save_new_checkpoint` et
`load_checkpoint`. Son format de 120 octets (`SMRPCV01`) conserve
l’horloge, l’état de la paroi, le stock total et les paramètres des
chambres, et la référence d’occupation. Il ne contient pas les
entrées futures ni une preuve d’origine. Un fichier existant n’est
pas écrasé et le chargement est en lecture seule. La reprise sur
un fichier fiable suppose la même suite de paliers.

Pour reprendre le même programme dans un nouveau processus :

```text
simumonde-medical reciprocal-wall-save 2 point.bin < program.tsv
simumonde-medical reciprocal-wall-resume point.bin < program.tsv
```

La coupure doit se trouver avant la dernière phase. La sauvegarde
valide d’abord toutes les phases et affiche seulement le préfixe.
La reprise exige exactement les mêmes octets de programme, vérifie
l’état attendu à la coupure, puis affiche seulement la suite. Ces
deux traces, en retirant l’en-tête du suffixe, reconstituent celle de
`reciprocal-wall-run`. Le checkpoint n’est ni signé ni modifié
par la lecture ; la commande de sauvegarde ne l’écrase jamais.

`simumonde-medical reciprocal-wall-benchmark reference.tsv < program.tsv`
compare le résultat du même programme à une référence numérique fournie.
Le fichier commence par `p01-reciprocal-benchmark-v1`, puis une ligne
`tolerances` suivie des tolérances absolues d’air (L), de stock A (mL)
et de pression tenue A (Pa). Les colonnes suivantes sont `end_ms`,
`air_region_0_l`, `air_region_1_l`, `liquid_a_ml`, `held_a_pa`. Les
colonnes sont séparées par une tabulation. Les frontières doivent
coïncider exactement : pas d’interpolation ni de ligne ignorée. La
sortie donne les écarts maximaux et la première frontière en échec.
Un échec de tolérance rend un statut non nul. Cette comparaison mesure
un écart de simulation, pas une validation médicale de la référence.

`simumonde-medical reciprocal-wall-branch point.bin < alternate.tsv`
est une commande distincte de la reprise à l’identique. Elle permet
de modifier les phases futures d’une expérience mécanique fictive.
L’en-tête et toutes les phases déjà réalisées doivent avoir exactement
les mêmes octets. L’état sauvegardé est vérifié puis le nouveau suffixe
est évalué sans réécrire le checkpoint. Cette commande ne recommande
ni traitement ni réglage d’un dispositif.

`simumonde-medical reciprocal-wall-refined-run 16 0.02 0.8 0.02 < program.tsv`
compare, pour chaque phase, deux grilles exactes puis publie seulement
le résultat de la grille fine quand les écarts terminaux respectent
les tolérances (air en L, stock A en mL, paroi en cmH₂O). Le premier
argument borne les essais sur la grille grossière ; la subdivision
doit tenir exactement dans la durée entière en ms. La trace distingue
les grandeurs de fin de phase et les flux intégrés sur toute la phase.
Une phase refusée annule la trace entière. L’accord de deux grilles
n’est ni une borne mathématique générale, ni une précision clinique.

`simumonde-medical steady-inert-circulation` montre pourquoi deux
courants opposés peuvent mélanger un traceur même si le volume
net transféré vaut zéro. Les quantités inertes du banc passent
de 100/0 à 80/20 puis 70/30, tandis que les stocks liquides restent
120 et 80 mL. Le SDK refuse une phase dont les volumes changent :
ce mécanisme ne représente ni gaz du sang, ni médicament, ni organe.

`simumonde-medical transient-inert-advection` suit un traceur
inerte lorsque le volume change sur une seule connexion. Quand le
sens du débit s’inverse, la quantité emportée est celle du nouveau
compartiment donneur. Les stocks totaux de liquide et de traceur
restent distincts et conservés. Le modèle ne combine pas une
circulation de retour et l’advection transitoire dans un même pas.

`simumonde-medical directional-inert-advection` sépare les volumes
bruts de chaque sens quand le courant passif s’inverse au milieu
d’un même pas. Le traceur est transporté selon la concentration de
chaque donneur au début du pas ; il n’est pas remélangé en continu
pendant ce pas. Un retrait dépassant le volume initial du donneur
est refusé. Ce contrôle mécanique sépare le débit net de l’effet
sur le traceur et ne modélise pas un organisme.

## Kit autonome de réception (avant toute diffusion)

Le producteur assemble le paquet natif dans un ZIP reproductible avec
`scripts/package-p01-recipient-kit.py`. Le kit correspond à **une seule
cible** et à une révision exacte. Ne pas confondre l’empreinte du ZIP avec
celle du paquet natif à l’intérieur. Ni la fabrication du kit, ni
l’acceptation ci-dessous n’accordent de droits de publication.
Sur la cible native, depuis une copie de travail de confiance contenant
la révision choisie, préparer le kit sans écraser un fichier existant :

```sh
python3 scripts/package-p01-recipient-kit.py <runtime.tar> \
  --expect-sha256 <empreinte-du-tar> --expect-revision <revision-complete> \
  --output p01-recipient.zip
```

Le rapport du producteur donne l’empreinte du ZIP à transmettre par le
canal de confiance. La construction seule ne lance pas l’exécutable.

Le destinataire obtient le ZIP, les deux scripts de réception
`unpack-p01-recipient-kit.py`, `install-p01-runtime.py` et
`receive-p01-runtime.py` depuis une
source de confiance, ainsi que l’empreinte **du ZIP** et la révision
complète par un canal fiable séparé. Il n’a besoin ni du dépôt, ni de
Rust, ni d’un navigateur, ni d’une connexion pendant l’installation.

Pour vérifier et consulter le contenu **sans exécuter** l’installateur ou
le moteur, dans un répertoire parent que l’on contrôle :

```sh
python3 unpack-p01-recipient-kit.py <kit.zip> \
  --expect-sha256 <empreinte-du-zip> --expect-revision <revision-complete> \
  --unpack-dir p01-kit-inspecte
```

Pour accepter et installer le même kit, exécuter explicitement :

```sh
python3 receive-p01-runtime.py <kit.zip> \
  --expect-sha256 <empreinte-du-zip> --expect-revision <revision-complete> \
  --install-dir p01-local
```

Cette seconde commande contrôle les octets et la cible, exécute
l’installateur puis le scénario fictif sur une copie temporaire, et
installe dans la destination demandée seulement si le scénario et ses
deux reprises exactes passent. La destination doit être neuve. Elle
renvoie un reçu JSON avec la révision, la cible et les trois
empreintes (kit, paquet, exécutable). Ce reçu n’est ni une signature
ni une validation clinique.

### Rapprocher les preuves des trois plateformes (sans publier)

À partir de rapports **déjà vérifiés à la source**, le producteur peut
extraire les reçus natifs, un par cible :

```sh
python3 scripts/validate-p01-platform-evidence.py rapport-linux.json \
  --expect-revision <revision-complete> --expect-target x86_64-unknown-linux-gnu > linux.json
```

Même commande pour `x86_64-pc-windows-msvc` et `aarch64-apple-darwin`.
Les trois rapports doivent provenir de la **même révision exacte** ; ne pas
mélanger une pré-fusion, un test partiel ou des valeurs déduites. Le contrôle
local vérifie la cohérence interne des rapports, pas l’identité de leur
auteur ni leur provenance dans GitHub Actions.

```sh
python3 scripts/assemble-p01-candidate-evidence.py linux.json windows.json macos.json \
  --expect-revision <revision-complete> > p01-preuves.json
```

Le fichier indique les empreintes des trois kits, archives natives et
exécutables sans autoriser de diffusion. Pour employer cette matrice à la
réception, se procurer aussi le script de confiance
`assemble-p01-candidate-evidence.py` et l’empreinte de la matrice par un
canal séparé :

```sh
python3 receive-p01-runtime.py <kit.zip> \
  --candidate-evidence p01-preuves.json --expect-evidence-sha256 <empreinte-de-la-matrice> \
  --expect-revision <revision-complete> --install-dir p01-local
```

Le destinataire sélectionne la preuve de sa cible. Une entrée absente,
une révision ou empreinte incompatible ou un échec du scénario hors ligne
bloque l’installation finale. Conserver l’autorisation humaine et les
droits de remise séparément. La procédure ne produit aucune validation
clinique ni décision sur la V1.

### Comparer deux essais mécaniques à six paliers

`simumonde-medical reciprocal-volume-gate-fixture` compare le même
programme fictif avec et sans action d’un relais à deux seuils. L’entrée
du relais est la somme des deux excursions d’air **déjà engagées** au
début du palier. Sa mémoire est conservée entre les deux seuils. Pendant
un palier, aucune commande ne dépend d’une observation future et ni la
pression de paroi saisie, ni la commande de liquide ne sont modifiées par
le relais. Le tableau donne l’observation, l’état du relais, la consigne
effective et les deux états à la fin de chaque palier.

Choix du banc : réutiliser le modèle réciproque et préférer un relais
mathématique discret au contrôleur proportionnel existant, pour vérifier
les deux frontières de commutation et la persistance de la mémoire entre
elles. Les paramètres sont exclusivement inventés pour ce banc. Le test
sur les binaires installés compare douze lignes à une récurrence scalaire
indépendante. Il ne démontre ni stabilité générale, ni crédibilité
physiologique, ni traitement, ni réglage d’un dispositif réel.

### Rejouer un programme de paliers avec mémoire du relais

Les commandes ci-dessous acceptent le format TSV
`p01-reciprocal-program-v1` déjà documenté. Les seuils et la correction
sont des paramètres de calcul du banc fictif, pas des valeurs médicales.
Le programme versionné reste borné. Exemple d’un essai synthétique :

```sh
simumonde-medical reciprocal-gated-run 0.24 0.55 0.9 < essai.tsv
simumonde-medical reciprocal-gated-save 0.24 0.55 0.9 2 etat-p01.bin < essai.tsv
simumonde-medical reciprocal-gated-resume 0.24 0.55 0.9 etat-p01.bin < essai.tsv
```

La commande de sauvegarde imprime le préfixe et exige un chemin neuf ;
`2` suppose ici au moins trois paliers. La reprise imprime uniquement
le suffixe, avec les mêmes colonnes. Elle relit le programme octet pour
octet, compare les paramètres numériques exacts, puis reconstruit le
préfixe avant de retenir l’état mécanique **et** la mémoire du relais.
Un fichier modifié, un régime différent ou une même heure avec un état
différent ne donnent pas droit à une reprise. La sauvegarde seule ne
prouve ni son origine ni une compatibilité entre versions.

### Séparer la vue observable de la trace d’audit

```sh
simumonde-medical reciprocal-gated-observe 0.24 0.55 0.9 250 total-air-excursion < essai.tsv
```

La commande ne sort qu’un canal à la fois, sans informations internes du
relais, stocks ou réglages. La grille commence une période après zéro
et s’arrête à la dernière période entière connue. Chaque valeur provient
du dernier palier engagé à cette heure ou avant ; ni interpolation, ni
lecture du futur. Le champ `source_ms` identifie le palier utilisé.

- `total-air-excursion` (L) : somme des deux excursions fictives.
- `wall-gauge-pressure` (cmH2O) : pression de paroi en fin de palier.
- `net-liquid-transfer` (mL) : transfert net signé du palier, pas un débit.
- `oxygen-saturation` (%) : canal connu mais indisponible ; aucune valeur
  physiologique déduite d’un stock ou de la mécanique.

Une valeur nulle peut être disponible. Avant le premier palier engagé,
le statut est `no-source` ; après lui, un canal non modélisé reste
`unavailable`. Il s’agit d’observations logicielles fictives, ni de
capteurs, ni de données patients ou de validation clinique.

### Faire avancer la paroi, le liquide et un traceur inerte ensemble

`simumonde-medical reciprocal-inert-fixture` rassemble les mécaniques
de paroi et de liquide autour du même temps, avec un scalaire inerte
transporté par les volumes directionnels réellement intégrés. Le
premier palier connaît une inversion du débit passif ; le deuxième
fait agir le nouveau volume liquide sur le chargement de paroi.
Volumes bruts, retour imposé et transfert net restent distincts. Un
palier rejeté (notamment si un donneur initial est insuffisant) ne
publie ni état de paroi, ni état liquide, ni stock de traceur.

L’oracle du binaire installé compare indépendamment deux paliers,
vérifie la conservation des deux inventaires et quantifie les volumes
bruts. Le transport saisit la concentration initiale du donneur pour
chaque palier : c’est une approximation explicite, pas un mélange
continu exact, une représentation du sang, une saturation ni une
preuve de fiabilité clinique.

### Programmer l’essai couplé à partir d’un TSV

```sh
simumonde-medical reciprocal-inert-run < essai.tsv
simumonde-medical reciprocal-inert-observe 500 net-inert-transfer < essai.tsv
```

Le format `p01-reciprocal-program-v1` est le même que pour le banc
réciproque. Le programme commande les paliers de la paroi et du liquide
à partir d’un état initial fictif fixe. Le liquide entraîne le scalaire
inerte par les volumes directionnels réellement intégrés. Un palier
invalide rejette tout le programme avant l’émission de la trace.

La première commande renvoie l’audit d’ingénierie des paliers. La seconde
ne renvoie qu’un canal à la fois, avec heure de prélèvement, heure de
source et disponibilité. `net-inert-transfer` est la différence entre
les deux transferts inertes du **dernier palier connu**, en unités
arbitraires ; ce n’est ni un débit, ni une concentration, ni un cumul.
Les autres canaux sont `total-air-excursion`, `wall-gauge-pressure`,
`net-liquid-transfer` et `oxygen-saturation` (non calculé). Aucun
échantillon ne lit le futur ni ne révèle les stocks internes. Cette
commande n’est pas un simulateur physiologique ni un outil de soin.

### Reprendre l’essai couplé, y compris le traceur

```sh
simumonde-medical reciprocal-inert-save 1 essai.etat < essai.tsv
simumonde-medical reciprocal-inert-resume essai.etat < essai.tsv
```

Le premier appel imprime le préfixe et ne crée un nouveau fichier
qu’après exécution réussie de tout le programme. L’ordinal doit couper
l’essai avant son dernier palier. Le second imprime le suffixe : il
rejoue le préfixe et compare l’état exact de la paroi, du liquide et du
traceur au fichier. Le TSV doit être le même octet pour octet. Une
heure identique avec des stocks différents ne suffit pas. Le fichier
existant n’est pas écrasé et son format ne prouve pas sa provenance.
Ce contrat ne garantit pas de lire les fichiers d’un autre format ou
d’une future version.

### Comparer deux futurs depuis le même état validé

```sh
simumonde-medical reciprocal-inert-branch essai.etat < variante.tsv
simumonde-medical reciprocal-inert-compare net-inert-transfer essai.etat variante.tsv < essai.tsv
```

La variante doit garder exactement les en-têtes et les paliers déjà
exécutés, séparateurs compris. La bifurcation accepte un futur différent
et renvoie son suffixe sans modifier le fichier. La comparaison exige en
plus la même grille temporelle dans les deux futurs. Les deux calculs
partent de la même sauvegarde vérifiée en lecture seule. La différence
est calculée sur le canal sélectionné, pas sur les commandes ni sur les
stocks internes. `first_difference_index` compte à partir de zéro dans
le suffixe ; `none` indique l’absence de différence observable dans ce
canal, pas un modèle équivalent. Aucune valeur n’est inventée pour un
canal indisponible. Ce banc fictif ne représente pas un acte médical.

### Vérifier l’accord sur deux grilles de calcul

```sh
simumonde-medical reciprocal-inert-refined-run 32 0.1 3 2 < essai.tsv
```

La commande compare deux subdivisions temporelles emboîtées du même
palier écrit en TSV, à partir du même état déjà engagé. Les trois seuils
numériques sont respectivement pour chaque excursion d’air (L), le
liquide côté A (mL), et le scalaire inerte côté A (unités arbitraires).
Elle ne retient que la grille fine si deux grilles consécutives
aboutissent et respectent les seuils. Les lignes montrent les sommes de
transfert sur le **palier entier**, non les flux du dernier sous-pas.

Une grille ponctuellement trop grossière peut dépasser le volume
disponible chez un donneur même si le bilan liquide final est faible.
Le calcul peut alors être retenté avec moins de temps par sous-pas,
toujours du même état et dans le budget indiqué. Les autres erreurs
arrêtent l’essai. Un accord entre deux grilles ne démontre ni
convergence générale, ni borne d’erreur physique, ni validité clinique ;
il qualifie seulement la comparaison numérique demandée.

### Vérifier une référence terminale indépendante

```sh
simumonde-medical reciprocal-inert-reference reference.tsv < essai.tsv
```

Le fichier ASCII contient trois lignes : la version
`p01-inert-terminal-reference-v1`, l’en-tête ci-dessous séparé par des
tabulations, puis exactement une ligne de valeurs.

```text
elapsed_ms  total_air_l  liquid_a_ml  inert_a  abs_air_l  abs_liquid_ml  abs_inert
```

La commande vérifie l’heure terminale exacte et compare excursion d’air,
volume de liquide A et quantité de traceur A (unités arbitraires) aux
valeurs de référence avec des tolérances absolues. C’est une vérification
d’ingénierie des états, distincte de la vue observable. Le code retour
vaut 0 en cas d’accord, 3 pour une comparaison valide hors tolérance,
et 1 si l’essai ou la référence ne permet pas de comparaison (2 pour
un appel invalide). L’outil ne certifie pas la provenance de la référence,
un modèle physiologique ni une validité clinique.

### Reprendre un essai à grilles adaptatives

```sh
simumonde-medical reciprocal-inert-refined-save 64 0.1 3 2 1 essai-raffine.etat < essai.tsv
simumonde-medical reciprocal-inert-refined-resume 64 0.1 3 2 essai-raffine.etat < essai.tsv
```

Le fichier lie le programme, l’ordinal, le nombre maximal de sous-pas
et les trois tolérances exactes. La sauvegarde n’est créée que si les
paliers restants aboutissent aussi. La reprise recalcule le préfixe avec
le même plan, vérifie l’état mécanique et le traceur à l’octet près,
puis reprend seulement le suffixe. Les lignes incluent les décisions de
grille : raccordées, elles reproduisent la trace d’un essai intact.
Aucun fichier existant n’est écrasé. Aucune signature, validité
physiologique ou compatibilité entre versions n’est déduite.

### Faire évoluer les coefficients du banc à une frontière explicite

```sh
simumonde-medical reciprocal-inert-retune 1 2 1 1 1 2 < essai.tsv
```

Après le palier indiqué, le programme applique deux résistances
régionales, deux compliances régionales et une compliance de paroi.
La trace marque la frontière et les cinq valeurs du banc. Le changement
ne déplace pas l’heure, les excursions initiales, le liquide ou le stock
inerte. Seules les phases suivantes suivent les nouveaux coefficients ;
un échec tardif rejette l’essai complet. Cet exemple est un changement
de configuration mécanique fictive, pas un réglage d’équipement, un
traitement, une comparaison clinique ni un bilan d’énergie.

### Rejouer le changement après fermeture et redémarrage

Utiliser quatre paliers fictifs et une même source TSV. Les exemples
ci-dessous enregistrent après le deuxième palier, juste avant que
l'événement ne s'applique au troisième. Contenu d'exemple pour `essai.tsv`
(avec de vraies tabulations) :

```text
p01-reciprocal-program-v1
duration_ms	airway_cmh2o	muscle_cmh2o	external_b_pa	return_ml_per_s
1000	0	0	0	1
1000	1	0	0	0
800	0.4	0	0	0.3
700	0.2	0	0	0.2
```

```sh
simumonde-medical reciprocal-inert-retune 2 2 1 1 1 2 < essai.tsv
simumonde-medical reciprocal-inert-retune-save 2 2 1 1 1 2 2 reprise.bin < essai.tsv
simumonde-medical reciprocal-inert-retune-resume 2 2 1 1 1 2 reprise.bin < essai.tsv
```

Le premier argument est le nombre de paliers après lesquels appliquer
l'événement. Celui avant le chemin, à la sauvegarde, est le nombre de
paliers enregistrés. La sauvegarde et la reprise affichent chacune un
en-tête ; réunir leurs lignes de données reproduit les lignes du parcours
continu à l'octet près dans le scénario de référence. Le format versionné
`SMARTV01` lie les octets du TSV, le rang et les cinq valeurs binaires du
changement, et l'état conjoint effectivement rejoué. Même une écriture
numérique équivalente du TSV est une nouvelle source. Un point placé à
la frontière n'applique le changement que dans la reprise ; si le point
est après, le changement a déjà eu lieu et n'est pas réappliqué.

Choisir un fichier neuf dans un répertoire local non partagé et capable
de créer des liens physiques ; le document existant n'est jamais écrasé.
Le contrôle du préfixe n'est ni une signature ni une protection contre un
répertoire modifié par des tiers. N'utiliser que pour le banc fictif ;
aucune garantie de compatibilité interversions ou de durabilité après panne.

### Optional host that composes the neutral core with P01

This is not the standalone P01 runtime or the optional Pulse/BioGears
adapter. Given an authorized ZIP from the external-host producer, use
a trusted copy of `scripts/receive-p01-external-host.py` and obtain its
complete source revision, target and archive SHA-256 through a separate
trusted channel. The script does not use a digest from inside the ZIP. On Linux, also keep
a trusted copy of `scripts/install-p01-runtime.py` from the same verifier
revision beside it when using `--host-abi` or `--smoke`.

```sh
python3 receive-p01-external-host.py external-host.zip \
  --expect-revision "$TRUSTED_REVISION" --expect-sha256 "$TRUSTED_ARCHIVE_SHA" \
  --expect-target "$TRUSTED_TARGET"
```

This checks the ZIP and its producer evidence without extracting or running
it. Add `--host-abi` on the authorized GNU/Linux host for a read-only check
of the verified executable's GNU libc symbol floor. A successful inspection
can report an older host. Add `--smoke` instead to execute a disposable
private copy; Linux refuses a missing or unmet floor before staging it.
Either mode accepts `--max-glibc-floor VERSION` to enforce an explicit
deployment baseline independently of the current host's newer libc.
This checks GNU libc version requirements only, not the kernel, CPU feature
levels, other libraries, or general portability. On other platforms smoke
retains its native target check.
It needs Python, but no Git, Cargo, Rust or native physiology provider.
The smoke check starts two schemes from the packaged six-phase fictional
input, removes that input, and checks restart, non-mutating receipt replay
and the final model hash against the producer evidence. It does not install
the host permanently, verify a signature, authorize distribution, validate
a medical model or demonstrate compatibility with every OS/library version.

### Isoler les écarts de reconstruction Linux GNU

Le producteur peut relever les entrées visibles du build sans compiler ni
créer de paquet. Depuis le checkout de confiance :

```sh
python3 scripts/package-p01-runtime.py inspect-linux-build-inputs \
  --cargo "$(rustup which cargo)" --rustc "$(rustup which rustc)"
```

Conserver `inputs_sha256` séparément et l'exiger dans `export` et
`verify` avec `--expect-linux-build-inputs-sha256`. Un écart bloque la
construction avant toute publication du paquet. Sur succès, le rapport
rattache l'inventaire au paquet exact et la reconstruction compare toujours
les octets complets. La CI Linux relève et recontrôle ces entrées pour ses
deux constructions natives et sa vérification, sans joindre les exécutables
au journal.

Les empreintes couvrent Cargo, rustc, les candidats cc et ld du PATH et,
lorsqu'il est présent, rust-lld du toolchain. La version glibc observée
décrit l'hôte, pas le minimum ABI du binaire. Les empreintes ne disent pas
quel éditeur de liens a effectivement tourné. Elles ne couvrent pas toutes
les bibliothèques, le sysroot ou l'environnement. Une égalité entre profils
ne suffit donc pas à établir une reconstruction identique. Ce contrôle
n'est ni une signature, ni une autorisation de diffusion.

### Vérifier qu'un candidat contient effectivement les trois archives prévues

Avant toute remise, on peut comparer les ZIP réels à la matrice épinglée,
sans décompresser sur disque, installer ou exécuter leur contenu :

```sh
python3 scripts/verify-p01-candidate-artifacts.py p01-preuves.json \
  --expect-revision REVISION --expect-matrix-sha256 SHA_MATRICE \
  --expect-installer-sha256 SHA_INSTALLATEUR \
  --kit x86_64-unknown-linux-gnu=p01-linux.zip \
  --kit x86_64-pc-windows-msvc=p01-windows.zip \
  --kit aarch64-apple-darwin=p01-macos.zip
```

Obtenir les empreintes par une source séparément approuvée. La seconde
empreinte, facultative, doit correspondre aux octets de l'installateur de
la révision revue, pas à un installateur extrait d'un ZIP à vérifier.
Les ZIP, TAR, exécutables et installateurs sont vérifiés séparément.
Un installateur différent entre deux ZIP de la même révision est refusé.
`--allow-partial` nomme explicitement les plateformes manquantes et ne peut
pas déclarer une vérification des trois archives. Ce contrôle n'authentifie
pas la CI ni l'émetteur, ne remplace pas l'essai natif et n'autorise pas une
publication ou un usage clinique.

### Recipient checks before execution

Use `--expect-installer-sha256 HEX` with a digest obtained independently
of the kit to pin the exact Python installer as well as the ZIP. A pinned
candidate matrix must match the runtime and executable bytes in the
archive before the installer is launched. The recipient then measures the
disposable executable before its fictional smoke test and the final
installed executable before returning a successful receipt. A failure at
the final measurement means the destination is unverified and must not be
used; it is not automatically deleted. These are byte-identity and
technical smoke checks, not a signature, publication or clinical claim.

Le mode `--inspect-only` à la place de `--install-dir` vérifie les deux
archives et leurs empreintes sans écrire d'installation ni exécuter de
programme du kit. Le récepteur utilise l'installateur local de la même
révision, obtenu avec les deux autres scripts de confiance. Lors de
l'installation, seul le runtime vérifié est essayé dans un dossier jetable.
Cette vérification ne confère ni approbation de publication ni qualification médicale.

Conserver les octets Git de l’installateur local (fins de ligne LF), y compris
sous Windows. Le récepteur n’accepte pas une copie convertie en CRLF.

### Lots de cas fictifs avec un fournisseur explicite

Le client local `scripts/local-experiment-json.py` accepte un document
`simumonde-fictional-experiment-batch-json-v1` avec un seul `engine`
et deux à quatre entrées `cases`. Chaque entrée contient un `label`
distinct et un `experiment` au format fictif ordinaire. Les cas distincts
peuvent avoir des profils ou des paramètres différents ; ils ne partagent
jamais d'état de simulation.

`compile-batch` retourne les empreintes des requêtes. `check-batch`
vérifie chaque route auprès du même kit épinglé, sans charger de
fournisseur. `run-batch` prend les mêmes arguments, une configuration
native explicite et `--expect-batch-plan-sha256` avec l'empreinte du
rapport de `check-batch`. Le lot est revérifié entièrement avant le
premier lancement. Les résultats sont émis ensemble si tous les
calculs réussissent avec le même fournisseur épinglé.

Cela ne classe pas les profils ou les effets, ne rapproche pas les
moteurs et ne valide aucune prédiction de traitement. N'utiliser
que des données fictives et des modèles pris en charge.

Pour vérifier un reçu de lot hors ligne, utiliser `audit-batch` avec
le document et `--document-sha256`, le plan de prévol
(`--batch-plan` et `--batch-plan-sha256`) et le résultat
(`--batch-receipt` et `--batch-receipt-sha256`). Pour comparer un second
reçu sous le même plan, utiliser `compare-batch` et ajouter
`--batch-repeat` avec `--batch-repeat-sha256`.
Les empreintes doivent provenir d'une source de confiance séparée.
Ces commandes ne chargent ni kit ni moteur. Une différence de sortie
est rapportée par cas (statut 1) ; un reçu invalide est refusé (statut 2).
Deux reçus identiques n'attestent pas deux exécutions indépendantes,
la validité des modèles ou une comparaison clinique.

### Installer uniquement le kit relu avec son inventaire détaché

L’option de réception `--reviewed-bom inventory.cdx.json` exige aussi
`--expect-bom-sha256` et `--expect-installer-sha256`. Obtenez ces valeurs
et celles du kit par un canal indépendant. Le script de réception a alors
besoin des copies de confiance de `p01_recipient_inventory.py`,
`p01_native_header.py` et `p01-standalone-sbom.py` en plus de ses deux
compagnons habituels. Le contrôle réutilise les octets déjà capturés pour
vérifier le kit : un inventaire autre que celui de cet exemplaire, une
empreinte BOM différente ou un format natif inattendu arrêtent la réception
avant essai et installation. La preuve réussie indique
`reviewed_bom_sha256`. L’inventaire reste limité aux fichiers du paquet,
pas à toutes les dépendances système ni à une validation clinique.
