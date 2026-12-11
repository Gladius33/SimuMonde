# Évaluation isolée de Pulse pour SimuMonde

Ce chemin d’évaluation n’est pas le moteur médical livré. Il ne fait
partie ni du profil par défaut ni du socle neutre. Il ne contient pas de
moteur externe, de binaire, de données personnelles, de coefficients
cliniques ou de fichiers de modèles tiers.

Candidat : [Pulse Physiology Engine 4.4.0](https://pulse.kitware.com/_docs.html),
[tag officiel `REL_4_4_0`](https://gitlab.kitware.com/physiology/engine/-/tree/REL_4_4_0),
révision `5e29e5b13710a08cec90874be7d36ecb192ebcda`. Le moteur
C++ calcule les observations et possède l’unique état physiologique.
SimuMonde n’écrit pas de nouveaux paramètres de physiologie à sa place.
Consulter les fichiers LICENSE et NOTICE du moteur et les droits des
données avant toute réutilisation/distribution. Le lien du candidat ne
sélectionne pas une licence pour SimuMonde.

Installer et vérifier Pulse séparément selon sa documentation, avec
CMake 3.31 ou supérieur pour cette source. Le répertoire désigné par
`PULSE_INSTALL` doit contenir sa configuration CMake et un jeu de données
synthétiques généré à partir de la **même révision** par les outils
officiels. Un nom de paquet similaire dans un registre n’est pas une
preuve de provenance. Ne pas mélanger états sérialisés et versions.

~~~sh
cmake -S tools/pulse-evaluation/native -B build-pulse-probe \
  -DCMAKE_PREFIX_PATH="$PULSE_INSTALL"
cmake --build build-pulse-probe
~~~

`pulse-profile-probe` reçoit le chemin des données, le profil (sexe du
modèle, âge, taille, masse), le stimulus synthétique, son intensité et la
durée comme paramètres. Les seules actions de cette sonde sont `none`,
`exercise` et `acute-stress`. Aucun cas patient n’est codé en dur.
Les limites servent à l’essai reproductible, pas à l’éligibilité d’un
patient. Le candidat calcule deux signaux physiologiques et mesure
séparément la divergence d’une reprise en mémoire. Un écart hors
tolérance est rendu explicite par `replay-drift-observed` et ses
résidus. Les observations comparées sont celles des exécutions sous
initialisation fraîche, pas des sorties de reprise. Aucune reprise
exacte n’est promise. Il refuse les entrées hors contrat et ne déduit
pas de maladie ni de traitement. Aucune validité clinique ou
pédagogique n’est revendiquée par ce test de connexion.

Le contrat médical attendu demeure une API commune aux modèles
pris en charge, avec profils, conditions et interventions fournis en
entrée. Un fournisseur doit pouvoir déclarer explicitement qu’une
capacité manque ; ce qui n’est pas modélisé ne doit jamais être simulé
par une valeur fictive de remplacement. BioGears serait un comparateur
technique potentiel, pas un deuxième propriétaire du même état ;
un composant pharmacologique spécialisé demanderait un contrat et une
validation séparés.

L’API Rust d’évaluation est une crate séparée et sans dépendances. Elle
n’embarque pas Pulse, ne modifie pas les fonctionnalités du paquet par
défaut et met le moteur dans un processus distinct. Le chemin du binaire
et celui des données proviennent de la configuration de l’opérateur,
pas des données du patient.

~~~sh
cargo build --manifest-path tools/pulse-evaluation/api/Cargo.toml --locked
cargo test --manifest-path tools/pulse-evaluation/api/Cargo.toml --locked
~~~

Cette bibliothèque reçoit des paramètres typés, vérifie le fournisseur
et contrôle une sortie bornée. En cas d’échec elle n’invente pas de
courbe et ne bascule pas vers le démonstrateur P01.

Mode `compare` : fournir le profil une fois, une durée et deux à huit
couples explicites `ACTION INTENSITE`. Chaque branche initialise le
fournisseur séparément. La commande refuse une alternative non prise en
charge avant de lancer les calculs, et n’émet aucun résultat si une
branche échoue ou si leurs observations initiales diffèrent. Comparer
des observations n’équivaut ni à prouver la lignée d’un état ni à
recommander une intervention. Le programme `verify.py` reproduit le
contrôle technique sur un jeu de données généré et inventorié ; il ne
constitue pas une validation médicale.

~~~text
simumonde-pulse-api-probe compare BINAIRE_PULSE RACINE_DONNEES female 39 1.66 63 10000 none 0 exercise 0.15 acute-stress 0.15
~~~

### Préparer et vérifier les données de l’essai Linux

Pour produire les fixtures officielles du tag épinglé, compiler
l’installation amont avec `Pulse_JAVA_API=ON` et un JDK disponible,
sans mélanger ses états avec une autre version. Le générateur amont
efface plusieurs répertoires relatifs : cette commande l’exécute
uniquement dans un dossier de sortie neuf, jamais dans l’installation
ou dans le dépôt. Elle vérifie la révision, le classeur et les fichiers
requis, puis écrit un inventaire SHA-256.

~~~sh
python3 tools/pulse-evaluation/stage-data.py \
  --source "$PULSE_SOURCE" --install "$PULSE_INSTALL" --java "$JAVA_HOME/bin/java" \
  --output "$PULSE_DATA_ROOT"
python3 tools/pulse-evaluation/verify.py "$PULSE_PROFILE_PROBE" \
  "$SIMUMONDE_PULSE_API_PROBE" "$PULSE_DATA_ROOT"
~~~

Le vérificateur compare les observations calculées par Pulse directement
à celles lues via l’API Rust. Il n’évalue ni la qualité scientifique du
modèle pour un patient réel ni l’effet d’un traitement. Réexécuter la
validation sur les autres systèmes avant de les annoncer pris en charge.

Ce contrôle sépare deux questions. Il exige l’accord entre l’appel
natif et l’adaptateur Rust, l’avancement du temps, le même départ par
profil et le refus explicite d’une action inconnue. Il indique
séparément, par profil et action, si un effet est observé sur les deux
signaux choisis dans les dix secondes. Une action acceptée n’est pas
forcément visible sur ces signaux. Utiliser
`--require-observed-change` pour faire échouer le contrôle sur cette
exigence supplémentaire, sans l’assimiler à une validation clinique.

### Résultat de référence : Linux, 4 décembre 2026

Le build natif du tag ci-dessus a été testé avec deux profils fictifs,
chacun avec un témoin et deux stimuli (six branches). Les six réponses
concordent avec l’appel direct ; une action inconnue est refusée sans
résultat. L’exercice modifie au moins un signal retenu pour chacun des
deux profils ; le stress aigu ne produit aucun effet observable sur
ces deux signaux dans cette fenêtre. Aucune des six reprises ne passe
la tolérance du test. L’écart absolu maximal de fréquence cardiaque
est de 3,93 × 10⁻⁶ battement par minute. Aucune reprise exacte,
simulation de maladie ou effet thérapeutique n’est établi.
Le manifeste des 92 fichiers produits localement est identifié par
`108bf3b2db3c286db762c08da2dfdc163329fe632ff398a45332763bbe40ab52`.

### Interroger le contrat avant un essai

`simumonde-pulse-api-probe capabilities` affiche un contrat TSV
versionné, sans lancer Pulse ni prétendre qu’il est installé. Il
indique les unités, les plages de test supportées par ce seul
adaptateur, les actions accessibles et les fonctionnalités absentes.
Le contrat ne décrit pas une population médicalement éligible. La
bibliothèque permet de sélectionner un fournisseur enregistré par son
identifiant exact ; un échec ne provoque aucun basculement. Une
comparaison lance toutes ses branches chez le même fournisseur.
L’utilisation de deux moteurs ne signifie pas que leurs états
physiologiques sont interchangeables.

### Échantillonner une exécution continue

Le mode optionnel `series` reçoit jusqu’à 32 offsets relatifs, en
millisecondes, strictement croissants. Le point zéro est ajouté
implicitement. Une seule instance fraîche réalise les pas natifs ;
si un offset ne peut être atteint par accumulation de pas natifs, ou
si une observation manque, l’appel échoue sans courbe partielle.
Ni interpolation, ni redémarrage entre observations. BioGears ne
déclare pas cette fonction dans le présent prototype.

~~~sh
simumonde-pulse-api-probe series "$PULSE_PROFILE_PROBE" "$PULSE_DATA_ROOT" female 39 1.66 63 none 0 200 1000 1400 3200 10000
python3 tools/pulse-evaluation/verify-series.py "$PULSE_PROFILE_PROBE" "$SIMUMONDE_PULSE_API_PROBE" "$PULSE_DATA_ROOT"
~~~

### Programmer un contrôle fictif sans redémarrage

`program` accepte jusqu’à huit changements d’un canal annoncé par le
fournisseur. L’instant zéro est obligatoire ; les instants suivants
sont ordonnés et strictement antérieurs au dernier échantillon. Au
même instant qu’un changement, l’échantillon est l’état atteint avant
ce changement ; celui-ci s’applique au pas suivant. La grille
effective du moteur est vérifiée avant tout pas et aucune série
partielle n’est rendue. Pulse ne déclare ici que `exercise`, un
contrôle technique normalisé sans sens thérapeutique ; BioGears ne
déclare aucun programme. Avec Pulse, le niveau zéro retire cette
action ; il ne réinitialise pas le sujet.

~~~sh
simumonde-pulse-api-probe program "$PULSE_PROFILE_PROBE" "$PULSE_DATA_ROOT" female 39 1.66 63 exercise 0:0 1000:0.15 5000:0 -- 200 1000 2000 5000 7000 10000
~~~

`verify-program.py NATIVE_PROBE RUST_PROBE DATA_ROOT` compare l’appel
natif et Rust, puis vérifie que le démarrage et le retrait ont lieu au
bon pas, par opposition à une exécution sans action et à une action
maintenue. Les résultats restent strictement techniques.

### Vérifier le branchement local avant simulation

`probe-info BINAIRE_NATIF DOSSIER_LOCAL` demande la version liée et
les opérations du protocole à l’adaptateur configuré, sans créer de
sujet ni fournir de données de profil. Pour BioGears utiliser le
préfixe `biogears` et un dossier de travail à la place du dossier
de données. Un binaire du mauvais fournisseur est refusé. Ce
contrôle porte sur ce que rapporte le binaire et sur la disposition
locale, pas sur sa signature, le hachage du jeu de données ou une
validation médicale. Les binaires restent sous la responsabilité de
l’opérateur.

`verify-local-provider.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
vérifie les deux branchements et le refus des deux inversions, avec
les bibliothèques externes résolues par l’installation locale.

### Comparer deux exécutions indépendantes

`compare-providers PULSE_BIN PULSE_DATA BG_BIN BG_WORK SEX AGE HEIGHT_M
WEIGHT_KG ACTION LEVEL DURATION_MS` soumet le même profil fictif aux
deux fournisseurs. Les deux contrats sont contrôlés avant la première
simulation. Chaque trace garde son origine et ses observations
initiales propres. Ce n’est ni une fusion des états, ni une moyenne,
ni une équivalence physiologique des intensités. Un résultat refusé
empêche d’afficher un résultat partiel. L’accord ou le désaccord
n’établit aucun effet clinique.

Les lignes `simumonde-independent-provider-run-v1` identifient la
version et la révision inspectées de chaque binaire, puis l’action,
le niveau et la durée demandés, et finalement le fournisseur et sa
trace. Le profil n’est pas recopié dans la réponse.
`verify-independent.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
contrôle le résultat de bout en bout face aux deux appels natifs
indépendants.

### Envoyer un scénario de données plutôt que des options

`run-scenario BINAIRE_NATIF DOSSIER_LOCAL REQUETE.tsv` exécute un
fournisseur ; le préfixe `biogears` le sélectionne explicitement.
`compare-scenario PULSE_BIN PULSE_DATA BG_BIN BG_WORK REQUETE.tsv`
soumet le même document aux deux moteurs, en gardant leurs résultats
séparés. Le fichier ne choisit aucun chemin ou exécutable. Il est lu
sans modification et contient exactement trois lignes, les champs
étant séparés par des tabulations :

~~~text
simumonde-synthetic-scenario-v1
profile	female	53	1.70	66
request	exercise	0.15	10000
~~~

Unités : années, mètres, kilogrammes ; action déclarée par le
fournisseur, niveau normalisé, durée en millisecondes. Ce n’est ni
un dossier patient ni un format clinique. Les champs ou actions
inconnus sont refusés ; aucun domaine manquant n’est inféré.

`validate-scenario REQUETE.tsv pulse-4.4.0 biogears-8.2.0` vérifie
seulement les contrats déclarés, sans binaire et sans lancer de
simulation. `verify-scenario.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` vérifie que le même document soumis aux deux moteurs
donne les mêmes lignes que la commande équivalente, sans modifier
le fichier et sans accepter d’option pour un chemin natif.

### Rejouer depuis le profil et vérifier le préfixe observé

Pour un contrôle fictif Pulse, `program-witness BINAIRE_NATIF DOSSIER_LOCAL
SEX AGE HEIGHT_M WEIGHT_KG ACTION N CHANGE... -- OFFSET...` affiche
une attestation technique au format TSV sur les `N` premiers points
(zéro compris, au moins deux points et avant la fin). Elle contient
les paramètres fictifs de l’ensemble du programme et les bits bruts
des observations. `program-replay` prend le fichier d’attestation
à la place de `N`, avec le même programme. Il réexécute depuis le
profil initial et ne rend que la suite, après accord bit à bit des
observations préfixes. Toute variation du programme, du fournisseur
ou d’une mesure préfixe provoque un refus sans résultat partiel.

Ce mécanisme ne charge pas un état sauvegardé et ne prouve pas
l’égalité d’un état interne, une signature ou une validité clinique.
Il est destiné à des essais fictifs bornés ; ne pas y introduire de
données patient. La génération n’écrit aucun fichier d’elle-même.

`verify-witness.py PULSE_PROBE PULSE_DATA RUST_PROBE` vérifie la
suite d’une exécution technique et le refus d’une mesure modifiée
d’un seul bit, ou d’un changement prévu dans la suite du programme.

### Choisir les observations retournées

`observe BINAIRE_NATIF DOSSIER_LOCAL SEX AGE HEIGHT_M WEIGHT_KG ACTION
LEVEL DURATION_MS SIGNAL...` interroge un fournisseur. Le préfixe
`biogears` active uniquement cet adaptateur. Les deux moteurs
peuvent retourner, dans l’ordre demandé, les observations natives
`heart-rate` et `respiration-rate` (par minute),
`mean-arterial-pressure` (mmHg) et `tidal-volume` (mL).
Le résultat signale la version et la révision, l’horloge initiale
et finale, les unités et valeurs produites par le moteur. Aucune
valeur manquante n’est calculée par la couche Rust, et aucun seuil
clinique ni interprétation n’est appliqué.

`verify-observations.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
vérifie l’ordre, les unités et l’accord des réponses entre les
appels natifs et Rust, et le refus explicite d’une observation qui
n’est pas déclarée par cet adaptateur.

### Vérifier une condition initiale native sur un profil fictif

`condition-baseline BINAIRE_NATIF DOSSIER_LOCAL SEX AGE HEIGHT_M WEIGHT_KG
CONDITION PARAMETRE DUREE_MS` sélectionne une condition déclarée
par le fournisseur. Ce premier essai transmet au moteur natif Pulse
sa condition initiale `chronic-anemia`, sans recréer un modèle ni
interpréter un bilan sanguin. Le témoin explicite `none 0` n’applique
aucune condition. BioGears annonce désormais cette condition via son propre modèle, sans réutiliser l’état de Pulse.
La réponse contient le temps (s), la masse d’hémoglobine modélisée
(g) et la fraction d’hématocrite, à deux instants calculés par Pulse.
Le paramètre représente un réglage interne à l’essai
(sans unité) ; il n’évalue ni un patient, ni l’évolution d’une maladie,
ni un traitement. Il n’existe aucun diagnostic automatique.

`verify-condition-baseline.py PULSE_PROBE PULSE_DATA RUST_PROBE`
compare les deux appels au fournisseur (témoin et condition initiale),
l’accord natif/Rust et le refus préalable d’une condition inconnue.

### Fournir une condition initiale par fichier

`run-condition-scenario BINAIRE_NATIF DOSSIER_LOCAL REQUETE.tsv`
utilise le même contrat que `condition-baseline`. Le profil,
la condition et le réglage sont fournis, jamais inférés ; aucun
chemin ni exécutable ne peut apparaître dans le document :

~~~text
simumonde-synthetic-condition-scenario-v1
profile	female	39	1.66	63
condition	chronic-anemia	0.15
baseline	10000
~~~

`validate-condition-scenario REQUETE.tsv pulse-4.4.0` vérifie le
contrat statique sans démarrer de moteur ni attester son installation.
Ce format ne modélise ni progression pathologique ni traitement.

`compare-condition-scenario BINAIRE_NATIF DOSSIER_LOCAL REQUETE.tsv`
exécute le profil fictif deux fois sur Pulse : sans condition
initiale, puis avec la condition déclarée. Les traces restent
indépendantes et étiquetées. `verify-condition-scenario.py` vérifie
les deux réponses par rapport aux appels natifs et contrôle que le
fichier ne change pas. Ce n’est ni une inférence de condition
ni une comparaison de traitements.

`compare-condition-providers PULSE_BIN PULSE_DATA BG_BIN BG_WORK
REQUETE.tsv` exécute la condition initiale déclarée chez chacun des
deux fournisseurs pris en charge. La même entrée est transmise,
mais sa signification numérique reste celle de son moteur. Les
deux sorties sont séparées, pas de calcul de sévérité commune,
de progression clinique, ni d’évaluation de traitements.

`verify-cross-condition.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` vérifie les valeurs de chaque fournisseur face à
l’appel natif correspondant sur un scénario fictif.

### Faire avancer une condition fictive avec un contrôle synthétique

`condition-program BINAIRE_NATIF DOSSIER_LOCAL SEX AGE HEIGHT_M WEIGHT_KG
CONDITION PARAMETRE CANAL CHANGEMENTS... -- INSTANTS...` initialise une
condition fictive déclarée et applique ensuite un programme de
contrôles dans **la même** instance native. Pulse annonce cette
composition ; BioGears annonce seulement la condition initiale,
pas le programme. Les deux capacités prises isolément ne suffisent
pas pour déclarer leur composition disponible. Ce scénario n’évalue
ni médicament, ni intervention thérapeutique, ni progression clinique.

`verify-conditioned-program.py PULSE_PROBE PULSE_DATA RUST_PROBE`
vérifie l’accord des mesures avec l’appel natif et la différence
avec le même programme sans condition, sur un profil fictif.

### Décrire le scénario fictif complet dans un seul fichier

`run-conditioned-scenario BINAIRE_NATIF DOSSIER_LOCAL REQUETE.tsv`
utilise la même composition native que `condition-program`.
La condition, le contrôle, les événements ordonnés et les horloges
demandées sont des données. Ils ne choisissent ni le binaire ni
le répertoire de travail. Exemple fictif (tabulations) :

~~~text
simumonde-synthetic-conditioned-program-v1
profile	male	30	1.78	75
condition	chronic-anemia	0.15
control	exercise
event	0	0
event	1000	0.15
event	5000	0
sample	200
sample	1000
sample	5000
sample	10000
~~~

`validate-conditioned-scenario REQUETE.tsv pulse-4.4.0` ne lance
aucune simulation. Cette vérification déclarative refuse notamment
un fournisseur qui possède une condition initiale, mais pas le
contrat permettant de la composer avec le contrôle programmé.

La validation seule affiche le plan déclaré (condition, contrôle,
nombre de changements et d’échantillons, horizon en ms), sans
observations inventées. `verify-conditioned-file.py` vérifie
l’accord de la requête fichier avec la requête équivalente par
arguments et le refus préalable des fournisseurs incompatibles.

`capture-conditioned-witness BINAIRE_NATIF DOSSIER_LOCAL REQUETE.tsv N`
calcule et émet un préfixe d’observations (zéro inclus) lié aux bits
de la condition initiale, au programme complet et à l’identité
native. Puis `recompute-conditioned-scenario BINAIRE_NATIF
DOSSIER_LOCAL REQUETE.tsv TEMOIN.tsv` refait le calcul depuis
le profil d’origine. Il ne rend la suite qu’après accord bit à bit
du préfixe et refuse tout changement de paramètre ou de calendrier.
Il ne s’agit pas de restauration d’un état sauvegardé.

`verify-conditioned-witness.py PULSE_PROBE PULSE_DATA RUST_PROBE`
contrôle le recalcul d’un scénario fictif, le refus d’une condition
initiale modifiée et le refus d’un bit d’observation altéré.

### Local process request interface

A caller can pipe one of the documented versioned scenario formats to a fresh
adapter process, then close stdin. Use `request-stdin check PROVIDER` for a
contract-only check or `request-stdin run PROVIDER BINARY ROOT` for native
execution. Provider IDs are `pulse-4.4.0` and `biogears-8.2.0`; native
installation paths belong in trusted caller configuration, never the request.
The 4096-byte cap applies to the whole request. Use a subprocess deadline if
the caller might fail to close the pipe.

On success stdout contains the same rows as the corresponding file command, or
one versioned check receipt. Exit 2 produces no result on stdout and emits one
`simumonde-request-error-v1` TSV record on stderr. Its code distinguishes
`bad-invocation`, `unsupported-provider`, `input-read`, `input-too-large`,
`invalid-document`, `unsupported-request` and `native-failure`. Responses do
not echo rejected request bytes or operator paths. There is no socket listener,
provider fallback, clinical use or treatment support.

For a native Linux acceptance run with both local SDK probes installed, execute
`python3 verify-stdio.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
with the BioGears shared libraries discoverable. This checks exact equivalence
to the file entry points for the five supported synthetic provider/scenario
pairs and absence of a result for an unsupported composition.

The same local request interface accepts
`simumonde-synthetic-conditioned-comparison-v1`: one `profile`, `condition`
and `control` record as above, then ordered `reference OFFSET_MS LEVEL`
records, ordered `alternate OFFSET_MS LEVEL` records, and one shared set of
`sample OFFSET_MS` records. Records are TSV. Both schedules start at zero;
equivalent schedules are refused. This mode requires a provider that declares
conditioned programs. The adapter starts two independent runs with the same
inputs, checks every observed point through the first different effective
control bit-for-bit, and returns both complete traces on success. A changed
control takes effect after the observation at its boundary.

The first line reports provider, version, revision, boundary in milliseconds,
row count, and `observed-prefix-exact`. Each `pair` line carries a relative
offset in milliseconds, then native time in seconds, heart rate and breathing
rate per minute for the reference and alternate respectively. No hidden-state
equality, disease trajectory, treatment effect, or clinical interpretation
follows from this comparison. If a branch fails, neither trace is emitted.

### Optional loopback HTTP test API

`serve-local PROVIDER PORT MAX_CONNECTIONS [BINARY ROOT]` serves on IPv4
loopback only. Use port `0` to let the OS choose, and set a finite connection
budget between 1 and 32. Write a fresh, cryptographically generated 32-character
lowercase hex token followed by LF to the process's stdin before reading its
versioned address record. Keep the token out of command arguments and logs.
Each request requires `Authorization: Bearer TOKEN` and the announced numeric
`Host`, and the server exits on its connection budget or after an idle minute.

- `GET /v1/synthetic/contract` returns the declared provider capabilities without
  checking its installation or executing anything.
- `POST /v1/synthetic/check` validates a versioned scenario against that declaration.
- `POST /v1/synthetic/run` executes only when the operator supplied native
  paths. A request never selects executable paths or changes providers.

POST requires `Content-Type: application/vnd.simumonde.scenario+tsv` and an
explicit byte length from 1 to 4096. Success returns the same TSV body as the
equivalent process-interface call. The API does not expose every declared
native operation. Errors return a versioned error record and no partial
observations. The process handles one connection at a time, closes it after
one response, rejects browser origins, and does not provide TLS or remote
deployment. Do not proxy it, bind it outside its supported loopback interface,
or submit real patient data.

With the two native probes and Rust adapter built locally, qualify the actual
loopback path via `python3 verify-local-http.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE`. Set the BioGears shared-library lookup path as for
the existing native tests. This uses fresh local credentials and checks that
both actual providers produce the same result over HTTP and stdin for the
same fictional request.

`serve-local-both PORT MAX_CONNECTIONS PULSE_BINARY PULSE_ROOT BIOGEARS_BINARY
BIOGEARS_ROOT` selects two local configurations. The authenticated endpoint
`GET /v1/synthetic/providers` lists configured slots and labels their actual
installation unchecked. Address a specific provider via
`/v1/synthetic/PROVIDER/contract`, `/check`, or `/run`. With two configured
slots, unqualified single-provider routes return 409 rather than falling back.

`POST /v1/synthetic/independent/run` checks the same fictional request against
both provider declarations, executes two independent native runs, and returns
both results only if both complete. Its first TSV line identifies
`simumonde-independent-local-http-v1`, result count 2 and `not-combined`. Each
`provider` line gives an exact provider ID and the byte length of its following
result body. Clinical agreement, interchangeability and combined physiology
are not inferred. Set a caller deadline that accounts for two consecutive
native executions.

Use the same native Linux build configuration and
`python3 verify-multi-http.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
to check that the two framed result bodies match the engines when called
separately, and that a provider-specific request is rejected on the shared
route when the second provider does not declare it.

Use authenticated `GET /v1/synthetic/readiness` to distinguish a declared slot
from a verified local native adapter. Its `identity-verified` status means only
that inspection confirmed the expected linked engine, wire operations and
local layout; it does not initialize a subject or verify a simulation. Mixed
states are reported independently. A provider-specific `/native-info` route
returns that adapter's technical identity receipt. The independent run first
validates both input contracts and both configured native identities, before
attempting either simulation. Invalid or unavailable configured adapters yield
an error with no result and without echoing paths.

On GNU/Linux, `python3 verify-http-readiness.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` checks both identity receipts against the local
CLI and verifies that no simulation starts when the other installation is
unavailable.

`simumonde-synthetic-observations-v1` accepts the same `profile` and
`request` records as the simple scenario, followed by one or more
`observe<TAB>SIGNAL_ID` rows. The caller chooses order and only declared,
nonduplicated signals are accepted. Use `observe-scenario BINARY ROOT FILE`,
`request-stdin`, or authenticated `/check` and `/run` in the local HTTP API.
The check receipt lists the ordered signal IDs and units without running an
engine. Results carry native provider version and revision, clock bounds,
measurement units and values. The shared two-provider route returns each
result in its own frame; it neither infers missing measurements nor combines
the values.

With the same native Linux build configuration used above, run
`python3 verify-http-observations.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` to check the selected signal order, units and clocks and the
byte-identical observations through file and loopback request interfaces.

### Private GNU/Linux x86-64 API candidate

The standalone fictional API adapter can be packaged separately from native
providers. Run `scripts/package-p01-api-runtime.py` with the exact source
revision, trusted installed `cargo` and `rustc` executables, and an existing
output directory. Builds are offline and the archive records the GNU libc
symbol floor observed at link time. Rebuild on the same host and toolchain to
check archive reproducibility. No vendor binaries, resources or records are
embedded; the archive is not a signed release.

For an offline recipient, keep the trusted helper scripts
`install-p01-api-runtime.py`, `verify-p01-api-runtime.py`,
`package-p01-api-runtime.py` and `install-p01-runtime.py` together. Python is
the only tool needed to verify, install and test the already built adapter.
Provide `--expect-sha256` and `--expect-revision` obtained through a trusted
channel; do not treat an adjacent sidecar file as authority. Use a new
`--install-dir` under a directory you control. The `install` operation never
runs the executable. The separate `smoke` operation checks the installed
bytes again and tests the local API in a disposable directory with no native
provider configured. It does not show that the optional providers are
installed or that the runtime is medically qualified.

The opt-in `simumonde-synthetic-conditioned-audit-v1` document has the same
body as a conditioned program, but requests an audit record from the native
owner. Use a matching rebuilt Pulse probe, through `request-stdin` or the
authenticated loopback API. The audit separates observed samples from control
acknowledgments. A sample at the same offset is taken before the control, and
an acknowledgment is written only after the native engine accepted it. The
adapter checks the exact control values, offsets and native clock. This is
execution evidence, not proof of clinical effects or hidden-state recovery.
BioGears does not declare this operation.

Use `python3 verify-control-audit.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` on GNU/Linux to check actual accepted controls and clock equality
against direct local Pulse execution. The verification also checks that the
same audit request is refused on the shared two-provider route.

For a stateless observed-prefix witness, send
`simumonde-synthetic-conditioned-witness-request-v1` on its own first line.
For capture, follow it with a TSV `operation<TAB>capture<TAB>COUNT` row and the
complete conditioned-program document. The count includes the initial
observation and must leave at least one later sample. Keep the returned
witness on the caller side. To recompute, send the same envelope with
`operation<TAB>recompute`, the complete program, a line containing only
`--witness--`, and the saved witness. The entire envelope is subject to the
4096-byte request cap.

The adapter checks the recipe before any native work, then checks the linked
native identity, recomputes from the same declared starting inputs and
returns only the suffix after an exact observed prefix match. A conflicting
recipe, version or observation returns `witness-conflict` with no partial
data. This does not restore a native snapshot, prove equality of hidden
state, sign a witness or establish clinical behavior.

Use the matching Linux probes and
`python3 verify-http-witness.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
to compare capture and recomputation over HTTP to the separate file path.
The check rejects a change to the future controls and a one-bit alteration of
an observed prefix without exposing a partial suffix.

`profile-native-phases BINARY ROOT FILE` (prefix `biogears` for the other
native provider) profiles a simple fictional `none` or `exercise` request.
Rebuild the native probe with the optional `--phase-timing` operation. It
measures engine setup, initialization, control acceptance, the first advance
and a second equally long advance on the **same** initialized native engine.
Wall durations are microseconds in that order; the final three fields are
native simulation seconds before, between and after the advances. The
adapter rejects incorrect provider identity, malformed durations or clocks
that do not match both requested intervals. This is a bounded diagnostic on
one synthetic input, not a latency guarantee or medical validation.

Use `python3 verify-native-phases.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` on GNU/Linux for repeated measured phase receipts. The synthetic controls use the engine's declared normalized input; a warm
advance measurement is not a persistent-session API or a worst-case bound.

A `simumonde-synthetic-warm-plan-v1` document has a fictional `profile`
record followed by up to 16 TSV rows of `step<TAB>END_MS<TAB>LEVEL`.
Endpoints use absolute relative milliseconds, strictly advancing by
100–10000 ms per row and no more than 60000 ms in total. The normalized
level applies to the declared synthetic exercise control before that step.
Run the same verifier with `--case floating-grid` to cover a second
fictional profile and the 1100, 3900 and 8920 ms endpoints. The native
probe checks alignment to the loaded engine's fixed tick and advances by
the counted ticks rather than passing floating durations to the engine.

A matching native Pulse probe owns one initialized simulation for the
whole plan; it never restarts between rows. The adapter checks each native
clock and only emits results for a complete acknowledged plan. Each result
gives the native clock and bounded observed values, plus measured apply
and advance time in microseconds (not including initialization).

Use `request-stdin` or the authenticated local Pulse HTTP route. The
session ends after the plan and is not retained between HTTP requests.
The other provider does not declare this operation. No real-time latency
guarantee, clinical interpretation, or patient data is admitted.

Use `python3 verify-warm-session.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` on GNU/Linux to check the native completion receipt and the same
observations through the local API, and to compare with the separately
scheduled Pulse program. The measured advance times explicitly exclude
process initialization.

For a live local worker, `warm-session BINARY ROOT PROFILE_FILE` accepts a
document headed `simumonde-synthetic-warm-session-v1` with exactly one
fictional `profile` row and no control schedule. Wait for the acknowledged
starting clock, send a single `step<TAB>END_MS<TAB>LEVEL` line and read its
confirmed output before choosing the next step. Send `quit` for the
completion receipt. The Rust SDK owns and reaps this one worker; any
uncertain write, invalid native acknowledgment or timeout terminates the
handle rather than attempting an implicit retry. Verified initialization
and per-step timeouts are bounded separately. This is a local process
interface, not a retained session between HTTP requests.

Use `python3 verify-interactive-warm-session.py PULSE_PROBE PULSE_DATA
RUST_PROBE` on GNU/Linux to issue later commands only after the actual
previous receipt. It compares all three accepted steps to a separate native
Pulse program and verifies that a stale step ends the local command process
without publishing a new observation.

An opt-in loopback server can lease **one** initialized Pulse worker across
separate requests. Use the authenticated
`/v1/synthetic/pulse-4.4.0/warm/{open,step,status,close}` routes. POST
`open` with the fictional warm-session profile, then send
`simumonde-synthetic-warm-step-v1`, a TSV
`cursor<TAB>GENERATION<TAB>ELAPSED_MS` row and a
`step<TAB>END_MS<TAB>LEVEL` row. Use the cursor the server last
acknowledged, never guess or automatically retry a step after a lost
response. GET `status` returns the last verified cursor and observation
without advancing. POST `close` with
`simumonde-synthetic-warm-close-v1` and the current cursor. Every POST
document ends in LF. Generation is process-local, not a credential.
Authenticate every request, including status.

After 30 seconds idle without an accepted step, the listener reaps the
leased worker; status checks do not extend the lease. A stale cursor
or a second concurrent session returns 409 without native work.
Ordinary native runs are refused while the lease is active. The server
connection budget includes all requests; server shutdown also drops
the lease. This is a bounded local technical interface, not a remote
service, durable state store, clinically validated model, or latency
guarantee.

Use `python3 verify-leased-warm-http.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` on GNU/Linux to verify a genuine local lease: compare three
acknowledged observations to the native program, simulate a lost
acknowledgment, attempt a stale retry, close explicitly, and test expiry
of a second idle lease.

For a declared starting model, the Pulse warm-session profile may instead
start with `simumonde-synthetic-conditioned-warm-session-v1`, followed by
the same fictional profile row and a
`condition<TAB>MODEL_ID<TAB>MODEL_PARAMETER` row. No condition is
inferred from profile attributes. A matching rebuilt native probe must
acknowledge the exact condition and parameter before the lease becomes
usable. The additional `initial-condition` record contains the explicit
model identity, dimensionless model parameter, modeled hemoglobin mass
in grams, and modeled hematocrit fraction. The live worker remains the
single state owner as later controls arrive.

These starting observations are local synthetic computations tagged with
native provenance, not clinical measurements, diagnosis, disease
progression or therapeutic effects.

Use `python3 verify-conditioned-warm-http.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` on GNU/Linux to check two initial model
observations and three live acknowledgments against separate real Pulse
executions. The fixture is fictional and the API refuses undeclared
conditions before opening a native worker.

The optional Rust evaluator exposes `RecordedWarmSession` with an
in-memory `WarmPrefix` of acknowledged synthetic steps. Its reconstruction
creates a fresh native runtime, verifies the exact native revision,
starting clock and any initial model observations, and recomputes the
bounded prefix. It refuses to return a usable owner if any verified
observation differs. Host duration is intentionally not part of this
comparison. A successfully reconstructed owner continues from the same
acknowledged simulation frontier and still refuses stale steps.

This does **not** deserialize native state, prove hidden-state equivalence,
persist an HTTP lease, or restore a crashed caller's memory. The caller
must retain its own typed prefix and supply trusted native assets. The
example exercises the SDK with separate native processes and compares
observations with an uninterrupted native calculation:

```sh
cargo run --release --locked --offline \
  --manifest-path tools/pulse-evaluation/api/Cargo.toml \
  --example verify_reconstruction -- PULSE_PROBE PULSE_DATA
```

The example is synthetic; it does not predict disease or treatment effects.

A confirmed prefix can also be exported as a bounded versioned record and
reloaded by another process. It is an unencrypted synthetic command and
observation record, not patient storage or native state. Use a
caller-controlled local directory with hard-link support. Export flushes
the draft contents before publishing a new pathname; it does not overwrite
an existing record or promise power-loss durability. Records are not
authenticated by their format. Keep trusted provenance and reconstruct
before treating an observation as confirmed; a structurally plausible
changed marker must still agree with actual native replay.

Build the optional `verify_prefix_file` example from the same manifest,
then run `python3 verify-prefix-file.py BUILT_EXAMPLE PULSE_PROBE PULSE_DATA`.
This witness writes a fictional two-step prefix in one process, verifies
and continues it in a different process, and requires exact agreement
with a separate uninterrupted runtime. It also checks that a one-bit
change in a plausible decoded observation is rejected by native replay.

The authenticated loopback Pulse evaluator can also export the exact
acknowledged prefix from the currently active cursor. POST
`warm/export` with `simumonde-synthetic-warm-export-v1` and the current
`cursor` TSV line. The exported `simumonde-synthetic-warm-record-v1`
document has a single lowercase hexadecimal `record` field. POST that
same bounded document to `warm/rebuild` only when there is no active
lease. Reconstruction starts a new native engine and replays the
record before returning a fresh process-local generation; it refuses a
changed observation without exposing a usable owner. Export does not
advance, extend the lease or write files. The client must retain its
own output under trusted provenance. Neither route transfers the old
cursor or stores a native checkpoint. This is a local synthetic
evaluation process, not a medical or remote service.

Run `python3 verify-http-replay-record.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` to verify the two-prefix and one-suffix rows
against a separate native Pulse program under Linux.

The optional local Pulse 4.4.0 respiratory baseline adapter adds a
separate, stateless, declared initial model exposed according to the
[upstream scenario documentation](https://pulse.kitware.com/_scenario_file.html).
Run `simumonde-pulse-api-probe respiratory-contract PULSE_PROBE PULSE_DATA`
to confirm the matching rebuilt probe and discover input names and
observation units. Run `respiratory-baseline PULSE_PROBE PULSE_DATA FILE`
with a fictional `simumonde-synthetic-respiratory-baseline-v1` document:
one profile row, one `duration-ms` row, then optionally a declared
`condition` row and exactly one `parameter` row per declared name. All
values are supplied as data. Names are mapped explicitly regardless of
row order; omitted or extra parameters, compound conditions and clinical
interventions are refused. Provider model parameters are not clinical
severity scores. Native status or a missing output never falls back to
pretend values.

The returned rows carry the calculated respiratory observations in
seconds, breaths per minute, mL, and L/min, before and after the
bounded elapsed interval. This branch is separate from the warm
single-owner/record format and evaluates neither disease progression
nor an intervention. No medical validity is claimed.

Use `python3 verify-respiratory-model.py PULSE_PROBE PULSE_DATA RUST_PROBE`
for the two-profile GNU/Linux native acceptance, including two separate
native processes per fixture and refusal of unknown inputs before native
setup.

The same authored respiratory baseline document is accepted on
`request-stdin check|run pulse-4.4.0` and authenticated loopback
`/v1/synthetic/pulse-4.4.0/{check,run}`. The existing file command
returns the same calculated receipt. The optional authenticated
`GET /v1/synthetic/pulse-4.4.0/respiratory-contract` and `check`
declare named inputs and output units without native execution. This
does not replace the existing general version-1 capability document or
prove that the native probe is installed; the explicit local
`respiratory-contract PULSE_PROBE PULSE_DATA` command checks the probe
contract. The other provider does not declare this model, and a
both-providers request does not execute this asymmetric scenario.

Use `python3 verify-respiratory-transports.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` to verify the identical calculated output
and local refusal boundaries under GNU/Linux. This remains a fictional
initial condition scenario, not a medical service or a therapeutic model.

A separate `simumonde-synthetic-respiratory-controls-v1` document
declares one supported respiratory starting model and contains a sequence
of `step<TAB>END_MS<TAB>NORMALIZED_EXERCISE` rows after the profile and
named parameters. The local process or authenticated loopback API checks
the entire timeline before opening any native engine. The configured
Pulse model accepts each explicit synthetic exercise boundary, advances
its own clock, and returns complete respiratory observations after the
step. An invalid accepted-control receipt or unmatched native clock
invalidates the entire output. No automatic detection, model switching,
drug, clinical intervention, or therapeutic prediction is implied.

Use `python3 verify-respiratory-controls.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` for the GNU/Linux comparison to a separate
native program and an explicitly neutral exercise control sequence.

A comparison uses a `simumonde-synthetic-respiratory-comparison-v1`
document with one profile, one starting condition, named parameters,
then `pair-step<TAB>END_MS<TAB>REFERENCE_LEVEL<TAB>ALTERNATE_LEVEL`.
Both sequences are author-supplied normalized exercise controls on
one explicit observation grid. It starts fresh independent Pulse
instances; it does not copy an engine snapshot or merge provider
states. The exact common observed prefix is checked. A changed input
is not reported as an observed change unless one of the returned
signals actually differs. No clinical significance, intervention or
treatment efficacy is inferred. Use
`verify-respiratory-comparison.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` for the native comparison through authenticated loopback
and stdin against separately scheduled native programs.

The Linux local adapter packager requires an existing caller-controlled
output directory and refuses an occupied final archive name before
starting its compiler. It writes one complete new archive without
replacing the previous file. No power-loss durability is implied.

After a trusted install, the optional `native-check` installer mode
validates that installed adapter's original trusted SHA and revision
before invoking its metadata-only probe. Supply the explicit
`--provider`, an installed native `--probe` and its operator-managed
`--native-root`, plus `--library-dir` only if that local native
installation needs it. The receipt gives the verified provider/version/
revision, expected layout and declared operations. It does not open a
physiology scenario or qualify a medical model. Provider files and
assets are not part of this package. The existing `smoke` check still
requires no native provider or compiler.

The optional `scripts/verify-p01-receiver-native-check.py` witness
performs both explicit checks with a disabled command search path,
and confirms refusal of a mismatched provider and incorrect trust SHA.

### Optional quiet modeled respiratory grid

`quiet-respiratory-grid-stdin check` accepts a
`simumonde-synthetic-quiet-respiratory-grid-v1` document followed by one
fictional `profile` row, `posture<TAB>unspecified`, and 3–13
`sample-ms<TAB>OFFSET` rows beginning at zero on the fixed 20 ms clock.
The final offset is at most 120,000 ms. Preflight starts no provider.
To execute, use `quiet-respiratory-grid-stdin run pulse-4.4.0 NATIVE DATA`
with absolute trusted local paths and the explicitly matching optional
native driver. No provider or modeled action is selected implicitly.

Both layers refuse unsupported posture instead of pretending to match it.
These are instantaneous outputs of one continuously advanced model, not
breath-by-breath spirometry or a reproduced experiment. The reported
minute ventilation is the native engine's rate–volume product.
This route does not accept or simulate disease, interventions, clinical
instructions, or a request to reproduce a seated cohort protocol. The
older 10 s respiratory-baseline document and common provider routes are
unchanged.
For private GNU/Linux verification, run
`verify-quiet-respiratory-grid.py NATIVE DATA RUST EMPTY_WORK_DIR`.

The same document is accepted on the common `request-stdin check|run
pulse-4.4.0` interface and on the authenticated, loopback-only
`/v1/synthetic/pulse-4.4.0/{check,study-check,run}` routes. Check describes the
wire contract; study-check verifies the optional installed driver without
running a model. The generic resolver refuses this document: explicitly
select Pulse and its configured native paths. The original standalone
command remains available and returns the same modeled samples.
Run `verify-quiet-grid-transports.py NATIVE DATA RUST` to compare all
three entry points with the pinned native driver on GNU/Linux.

The neutral `simumonde-fictional-experiment-v1` envelope admits the model
name `quiet-respiratory-grid-v1`. Its third line is
`model<TAB>quiet-respiratory-grid-v1`, followed by the explicit
`posture<TAB>unspecified` qualifier and the same `sample-ms` rows.
It takes no numeric model parameters. It lowers to the exact typed quiet
document before admission. `experiment-contract quiet-respiratory-grid-v1`
shows the required qualifier without implying driver installation.
The neutral document still requires an explicit provider. With the optional
BioGears driver installed, `request-stdin check|run biogears-8.2.0` accepts
the same typed or neutral document. Its last two run arguments are the
BioGears executable and a private writable work root, not Pulse assets.
`study-check-stdin biogears-8.2.0` checks the driver without advancing
the model. The older standalone Pulse command is unchanged. For the
same fictional inputs the two providers generate separate results;
they do not share patient state, calibrations, or clocks. Only the
independently measured elapsed offsets line up. No fallback or averaging.
See `biogears/README.md` for the optional cross-provider transport test.

With both providers configured on the local listener, authenticated
`POST /v1/synthetic/independent/study-check` returns both installed
study-contract statuses as length-prefixed per-provider frames without
running a model. This differs from `independent/check`, which only
checks declarations and uses no native paths. The subsequent
`independent/run` verifies both quiet drivers before either engine
starts: missing one returns 503 and no partial result. When both run,
the receipt contains two independent traces, not a joined physiology.

`p01-quiet-pair.py capture NEW_RECEIPT --request REQUEST ...` runs the
authenticated paired endpoint from two pinned local native providers in a
private Linux work directory. Its request is the neutral quiet-grid
document above. It needs the local Rust executable, the two provider
executables and their trusted digests, the pinned Pulse assets and the
known BioGears library directory (`--help` lists the exact arguments).
No opaque state, local filesystem paths, or listener token is recorded.
The receipt stores separate validated traces and binds them to the
exact original request and execution identities without overwriting an
existing file. Supply the trusted receipt digest to `verify` to recheck
the receipt without running either provider; `recompute` with the same
operator inputs starts two new instances and requires identical receipt
observations. This is recomputation, not saved-state restoration.
All profiles and observations must be fictional; this is not a
validated medical model, a model average or a prognosis.

`p01-exercise-pair.py` provides the same private capture, offline
verification and fresh recomputation for the existing author-supplied
`shared-exercise-v1` document. Use the same explicit executable and
library identities. Supply `onset-ms`, `withdrawal-ms` and the
normalized `exercise-level`, not a physical workload or a prescription.
Each provider's computed reference and exercise observations are
separately preserved; reported differences are checked against those two
arms, and none is accepted before the sample-before-control boundary.
This tool has a separate receipt schema and does not infer a treatment
effect or compare providers as interchangeable models.

For a private, reproducible handoff, the opt-in
`p01-offline-kit.py build --with-independent-pair` flavor packages the
exact API archive and the tracked pair scripts only. Verify and extract
with the same flag, known kit digest and exact revision. The extracted
`scripts/run-independent-pair-kit.py` has four explicit modes with
`--kind quiet` or `--kind exercise`: `preflight` checks an authored
request; `verify` binds a receipt digest without starting a model;
`capture` and `recompute` require both separately pinned local native
probes, BioGears libraries and Pulse data. On those modes it installs
the checked Rust binary in a fresh private directory and invokes the
same authenticated local pair route. The kit contains no provider,
state, treatment estimates or authorization to distribute.





For a separate private, nonclinical replay audit use
`verify-quiet-replay-audit.py --probe NATIVE --probe-sha256 TRUSTED_SHA
--data DATA --manifest-sha256 TRUSTED_MANIFEST_SHA`.
It compares the uninterrupted reference with JSON and binary checkpoint
round trips into a fresh engine in the **same process**, at two explicit
cuts. The full snapshots never leave that process. The independent
verifier checks native clock alignment and confirms that the
uninterrupted samples agree with a separate nonserializing run.
The optional `--require-sampled-exact` exits 3 when any observed
value differs, including signed-zero differences; a diagnostic still
explains the sampled drift. No general native replay claim, experimental
protocol equivalence, patient applicability or clinical interpretation.


### Fictional externally triggered airway transition

A separate `simumonde-synthetic-airway-transition-v1` document has a
fictional `profile` row, then
`event<TAB>MODEL<TAB>ONSET_MS<TAB>MODEL_LEVEL`, then 3 to 16
`sample<TAB>OFFSET_MS` rows on the pinned Pulse 20 ms clock. The grid
begins at zero, includes the nonzero onset boundary before the event,
and has at least one later sample; the horizon is capped at 60 seconds.
The single declared event `pulse-airway-obstruction-v1` maps to the
versioned Pulse airway-obstruction action described in the
[provider methodology](https://pulse.kitware.com/_respiratory_methodology.html).
The level is normalized model input, not a medical severity scale.
`none` requires zero and permits a matched unperturbed model run.

The local process (`request-stdin check|run pulse-4.4.0`) and authenticated
loopback routes accept the same document. The check declares modeled
oxygen saturation (fraction), heart rate, respiration rate and tidal volume with
units, and executes nothing. The run requires the matching rebuilt
optional Pulse probe and exact event acknowledgment. It refuses an
unsupported provider; it does not invent a BioGears equivalent.
`verify-airway-transition.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE RUST_PROBE`
compares two fictional profiles, positive and neutral arms against
separately executed native processes under GNU/Linux. Earlier sample
equality and a later observed difference are checked. The trigger is
externally scheduled, not a model of spontaneous disease progression,
a treatment, patient monitoring or a clinically validated simulation.

### Optional comparison of named virtual support actions

A `simumonde-synthetic-airway-support-comparison-v1` document has the same
fictional profile, airway event and observation grid as the airway
transition, with one additional
`support<TAB>pulse-default-virtual-support-v1<TAB>OFFSET_MS` row between
the event and the samples. Substitute `pulse-alternate-virtual-support-v1`
for a separate run against the same no-action reference.
The support boundary is after the event,
must appear on the grid, and must precede the final sample. No device,
dose, or care setting is accepted. The named actions refer only to
pinned Pulse training presets, not recommended settings. The same document works through stdin and the
authenticated loopback API; the unconfigured check runs no model.

Two separate native model instances start from the same declared profile
and event. The reference receives no support action. The alternate must
acknowledge the modeled action; both runs must match exactly through
the sampled boundary before that action. The result identifies the
first later observed difference, or reports no observed difference.
It does not assign benefit, model spontaneous disease progression, or
make a recommendation or claim of clinical validity.
Run `verify-airway-support-comparison.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` against the matching rebuilt probe on GNU/Linux to compare
two fictional profiles with both named presets and the same no-action
reference. The named branches must produce distinct traces in those fixtures.

### Declare compatibility before choosing a provider

`resolve-stdin` and authenticated `POST /v1/synthetic/resolve/check`
classify the exact same bounded scenario document by declared
compatibility only. Stdin considers both built-in declarations; HTTP
considers the operator-registered providers. A machine-readable receipt
lists zero, one, or multiple compatible providers, with their operation
IDs. It inspects no installation, initializes no model and expresses no
preference about clinically suitable settings.

An operator who wants to dispatch by that rule may use authenticated
`POST /v1/synthetic/resolve/run`. It runs only if exactly one registered
provider declares compatibility, then uses that provider's unchanged
native configuration and receiver. An ambiguous declaration requires
an explicit provider choice via the existing routes; unavailable or
unconfigured native dependencies fail without switching providers.
Neither request carries a host pathname, nor can a run displace a live
interactive owner. The run receipt identifies the provider and row
format; it adds byte length and leaves the existing scoped result intact.

Run `verify-provider-resolution.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` for the GNU/Linux local acceptance test with both declarations
registered. It compares a uniquely routed fictional event to the exact
same scenario submitted directly and verifies refusal of both an
ambiguous run and invalid input.


### Run from a local process without opening a network listener

Set the following paths for the trusted installed adapter and separately
configured Pulse native probe and data root. The example is wholly fictional
and is supplied as caller data, not compiled into the adapter.

```sh
DOCTSV=tools/pulse-evaluation/examples/fictional-airway.tsv
"$SIMUMONDE_P01_ADAPTER" resolve-configured-stdin pulse-4.4.0 < "$DOCTSV"
"$SIMUMONDE_P01_ADAPTER" resolve-run-stdin pulse-4.4.0 "$PULSE_PROBE" "$PULSE_DATA" < "$DOCTSV"
```

The first command checks declaration only; it does not inspect a native
package or run anything. The second runs a unique configured match.
The operator can provide two provider IDs for the check and two
`PROVIDER PROBE ROOT` triples for the run, in either order. The run's
receipt and scoped observation body are identical to the authenticated
loopback run for the same configuration. A nonexistent or faulty selected
installation does not cause a retry on another provider. A refusal
uses exit status 2 and a versioned error on stderr, with no partial result.
This input represents an external fictional event observed on a fixed grid,
not a patient prediction, endogenous disease progression or a treatment.

### Optional observational course from an initialized fluid model

The `simumonde-synthetic-fluid-course-v1` request accepts a fictional
profile, one named initial state and a bounded observation grid. An
`initial-state<TAB>none<TAB>0` row selects the neutral initialization;
`initial-state<TAB>pulse-hydration-initial-state-v1<TAB>LEVEL` selects
the pinned Pulse technical model parameter. This is a dimensionless
vendor parameter, not a clinical classification or a measured input.
Use at least three ordered samples, starting at zero, no later than
60 simulated seconds, in multiples of 20 ms. There are no runtime events,
care settings, or therapies in this contract. The model advances on its
own and returns core temperature, total fluid volume and heart rate.
A difference need not mean improvement or worsening.

The [upstream Energy methodology](https://pulse.kitware.com/_energy_methodology.html)
describes the model's simplifying assumptions; the modeled initial state
is applied during stabilization, not a new disease trajectory or a
patient prediction. Use `verify-fluid-course.py PULSE_PROBE PULSE_DATA
BIOGEARS_PROBE RUST_PROBE` against matching rebuilt binaries to compare
direct native output, stdin, and authenticated local HTTP.

For a separate optional **inhaled training** branch, configure the native
build with `-DSIMUMONDE_PULSE_SHOWCASE=/path/to/AsthmaAttack.json`. Use the
unmodified showcase from the pinned Pulse source revision; the build
checks its SHA-256. The fixture is not fetched or distributed here.
The [vendor methodology](https://pulse.kitware.com/_system_methodology.html)
describes the teaching scenario. The adapter only imports the two
designated native actions, not the vendor's initial patient, clock, output
paths, or executable scenario. It rejects the opt-in request if the
configured probe cannot prove its showcase contract. A successful response
requires observing modeled actuation, not merely accepting a command.

Select `pulse-showcase-inhaled-training-v1` in the support row. No caller
can submit drug, equipment settings, or native action documents. Use
`--with-showcase` on the comparison verifier. This is a fixed teaching
branch; its differences do not isolate the effect of any medication since
the branch includes a simulated breathing maneuver. No patient prediction,
efficacy claim or clinical use is supported.

### One reference and an ordered set of fictional branches

Use the `simumonde-synthetic-airway-support-set-v1` header for the
bounded batch. Replace the paired document's support row with
`support-set<TAB>OFFSET_MS<TAB>PRESET_1<TAB>PRESET_2` and optionally a third
distinct preset. Each native run uses the same declared fictional
profile, event and sample grid. One no-action reference is executed and
returned exactly once, followed by the branches in request order. No
branch is ranked. The response distinguishes an unobserved difference
from an actual difference; the study is rejected instead of returning
partial rows if any native arm fails. A batch that requests the showcase
requires the matching opt-in native build.

Run `verify-airway-support-set.py PULSE_PROBE PULSE_DATA BIOGEARS_PROBE
RUST_PROBE` for direct native, stdin, and authenticated local HTTP
comparisons. The results are training simulations, not clinical outcomes.

### Capture and replay a local fictional study

The dependency-free Python command `p01-study.py` can record a support set
with `capture RECEIPT --request REQUEST` and reproduce it with
`replay RECEIPT`. Both commands require `--rust PATH --pulse PATH --data PATH`
and independent trusted `--rust-sha SHA256 --pulse-sha SHA256 --manifest-sha SHA256`.
Use trusted, locally built executables and the technical manifest from
your verified Pulse dataset. A digest identifies bytes, not a publisher.
The tool copies only the hash-verified technical data entries into a
private temporary directory. Capture creates a new receipt without
overwriting a file; replay reruns the exact saved request and checks the
response byte for byte. `verify RECEIPT` checks internal integrity only:
it neither proves authenticity nor executes a simulation.

The receipt contains the complete fictional input and output. Do not
put patient records, names or clinical decisions in it. The optional
showcase still requires the matched native build. No vendor binaries
or assets are downloaded or included. Test a real build with
`verify-study.py RUST_PROBE PULSE_PROBE PULSE_DATA`.

### Discover studies before running them

Run `simumonde-pulse-api-probe study-catalog declared` for the supported
study schemas, time grid and named input choices. It does not inspect a
native engine. Use `study-catalog configured PULSE_PROBE PULSE_DATA` to
check the installed native driver's contract and discover whether the
opt-in showcase was compiled. Both only report capabilities; neither starts
a simulation. A native probe built from older adapter source is refused
rather than treated as having a capability based only on its Pulse version.

Authenticated local HTTP clients can request
`GET /v1/synthetic/pulse-4.4.0/study-catalog` for the same catalog; if the
server has no configured native installation it returns declarations only.
A configured catalog is not proof of clinical validity or of any
specific simulation outcome.

### Fictional renal observations

Use `simumonde-synthetic-renal-course-v1` in place of
`simumonde-synthetic-fluid-course-v1` for the same profile, starting state and
sample grid. An updated Pulse probe adds glomerular filtration and urine
production, both in mL/min, from Pulse's renal system. The older fluid schema and
its response are unchanged. The configured study catalog lists `renal-course`
only when the native probe declares it. There are no runtime interventions or
claims about kidney disease, treatment, or patient prognosis.

### Fictional renal stenosis initialization

`simumonde-synthetic-renal-stenosis-v1` uses Pulse's existing chronic renal
stenosis model, not an internally fitted disease model. The row
`initial-state<TAB>pulse-renal-stenosis-initial-v1<TAB>left<TAB>right`
takes independent normalized model parameters in [0, 0.6], with at least one
nonzero. For the matched neutral state, supply `none<TAB>0<TAB>0`.
The output adds renal blood flow in mL/min to the renal rates and reports both
parameters. This is post-initialization physiology, not stenosis progression,
a care intervention, or an individualized prediction. See the upstream
[Pulse renal methodology](https://pulse.kitware.com/_renal_methodology.html).

### Fictional digestive intake pair

Submit a `simumonde-synthetic-digestive-intake-v1` document using the fluid
profile and initial-state rows, then `water-input<TAB>offset_ms<TAB>model_mL`
before the sample rows. The offset must be an interior, nonzero sample.
The two completed runs share the same starting state and observation grid.
The model observes the boundary before applying the input. The API rejects
unequal pre-input trajectories rather than returning a partial comparison.
Output is a fictional simulation, not hydration, dosing, or treatment advice.
See [Pulse gastrointestinal methodology](https://pulse.kitware.com/_gastrointestinal_methodology.html).

### Fictional digestive alternatives in one request

Use `simumonde-synthetic-digestive-intake-set-v1` with the same profile,
initial state and sample rows. Supply two or three
`arm<TAB>id<TAB>offset_ms<TAB>model_mL` rows between the initial state and
the grid. Each arm has exactly one model input, uses a common no-input
reference and returns in request order. Its trajectory must match the
reference up to and including its own boundary. A failed arm rejects the
whole result. These are alternative model inputs, not treatment options.

### Compare separate physiological model responses

`simumonde-synthetic-exercise-model-course-v1` accepts the same profile,
exercise window, model-normalized input and sample rows as the original
BioGears course. It works with a specifically selected Pulse or BioGears
adapter. The authenticated loopback `/v1/synthetic/independent/run` route
accepts one such document and returns both complete provider-labeled
results when both native adapters are installed. Model differences are
exercise minus the independent no-action reference *within each provider*,
in the same units as the observed signals. Equal model inputs do not
establish equal physical work; no model state is shared, no output
is averaged or ranked, and numerical divergence is not clinical evidence.

The neutral envelope can select `shared-exercise-v1`, with exactly
`onset-ms`, `withdrawal-ms`, and `exercise-level`, a model-normalized
coefficient rather than watts. The profile and sampled boundaries are
submitted by the caller. Authenticated `POST /v1/synthetic/independent/check`
returns both labeled declarations without touching the native binaries.
It is not a readiness receipt. The run route rechecks both installed
identities and both `exercise-course` driver declarations before either
engine initializes. If a previously built Pulse probe does not advertise
that driver, rebuild it from this revision; there is no fallback.


### Fictional carbohydrate and glucose observations

`simumonde-synthetic-carbohydrate-course-v1` accepts the same profile
and initial-state rows, then `carbohydrate-input<TAB>offset_ms<TAB>model_g`.
It measures native gastric carbohydrate (g) and native blood glucose
(mg/dL) in separate no-input and input courses. It uses a sampled
interior boundary and up to 120 seconds on a 100 ms grid. The time
bound is a software constraint, not time-to-response evidence. It
rejects missing native glucose and does not infer a value from gastric
contents. This is a fictional model experiment; not nutrition advice,
a diabetes simulation, glucose prediction for patients or treatment.
[Upstream Pulse gastrointestinal method](https://pulse.kitware.com/_gastrointestinal_methodology.html).

### Neutral fictional experiment input

Send an ASCII TSV envelope to the existing check or run endpoint, or to
the corresponding stdin commands. This example asks for two paired native
water-model trajectories (one control and one with simulated input):

~~~
simumonde-fictional-experiment-v1
profile	female	43	1.68	65
model	digestive-water-v1
parameter	initial-hydration	0
parameter	at-ms	1000
parameter	water-ml	18
sample-ms	0
sample-ms	1000
sample-ms	2000
~~~

Model identifiers and exact parameter keys appear as experiment-model rows
in the declared Pulse study catalog. Fields can be ordered independently
within the parameter block. The selected model's existing parser still owns
its limits, units, clock and sample requirements; the response is unchanged.
Preflight (or a run with a configured driver) rejects an unlisted model with
unsupported-model (HTTP 422), without invoking a
provider. A known model still needs the matching configured native driver.
An accepted request is not evidence that a disease or treatment is modeled.

### Scheduled noninfectious COPD experiment

The fictional model copd-exacerbation-v1 accepts independent initial and
event coefficients for bronchitis and for each lung, an interior sampled
event time, and ordered samples. One Pulse instance is initialized for each
branch. The reference receives no exacerbation, while the event branch
receives the upstream COPD exacerbation action immediately after the boundary
sample. Heart rate, respiratory rate, tidal volume and expiratory resistance
come from Pulse, with no interpolation or missing-value substitution.

The branch tests compare exact native output rather than assuming a direction
of change. This forced event is not spontaneous disease progression, a
specific individual's prognosis, or a treatment comparison. Coefficients
are internal dimensionless model inputs, not clinical grades. Provenance:
[Pulse respiratory methodology](https://pulse.kitware.com/_respiratory_methodology.html)
and [Pulse scenario specification](https://pulse.kitware.com/_scenario_file.html).
Run the verify-copd-course.py verifier with the native Pulse executable,
matching data root, local BioGears executable used by the shared transport
fixture, and the release Rust executable.

### Native checkpoint audit for the fictional COPD experiment

Model copd-roundtrip-audit-v1 takes the same profile and scenario coefficients
as copd-exacerbation-v1 plus checkpoint-ms, which must be a sampled boundary
strictly after the event and before the last observation. In the native worker
Pulse serializes its binary state in bounded memory, reloads it into a fresh
engine, and advances both engines on the remaining sample grid. No binary
state is imported from or exported to the caller. The API reports separate
native clocks, measured signal agreement and maximum per-signal differences.
The clocks are not artificially synchronized after loading.

On the Linux fixtures the clock matched but some restored signals differed.
This audit is not exact scientific replay, engine-state equivalence,
portability across machines, or clinical validation. The verifier
verify-copd-roundtrip.py checks that the direct native diagnostics are
reported faithfully by both transports rather than checking that the vendor
serialization round trip magically removes observed differences.

### Two different mechanisms on one fictional COPD course

Model copd-support-comparison-v1 takes the same profile and scenario
coefficients as copd-exacerbation-v1 plus support-ms. This must be an
interior sampled boundary strictly after the exacerbation. The same
fictional initial state and event are run in three independent native
Pulse instances. One is the no-support reference; the others apply the
existing engine-default virtual oxygen action or the hash-pinned vendor
inhaled teaching action with its associated breathing maneuver. Neither
arm supplies settings, doses, or treatment choices for a patient.

The native worker observes each boundary before applying its action. The
adapter checks exactly matched prefixes, including native oxygen saturation.
It verifies which action the engine acknowledged and, for the combined
teaching maneuver, that the modeled inhaler became active. Differences can
reflect the breathing maneuver as well as inhaled delivery, so there is no
drug-only attribution, benefit ranking, or care recommendation. These
fixtures exercise the simulator and do not validate clinical treatment
response. Vendor modeling reference:
[Pulse respiratory methodology](https://pulse.kitware.com/_respiratory_methodology.html).

### Capture and recompute a study from an offline installed candidate

The private GNU/Linux API installer also offers study-capture and
study-recompute. Keep the helper tree alongside the trusted installer
(scripts/ and tools/pulse-evaluation/). Use the same trusted candidate archive
digest and source revision as for install; provide the separate, externally
trusted SHA-256 digests of the local Pulse executable and technical data
manifest. None of these native assets is distributed in the API archive.

Both commands require --install-dir, --receipt, --probe, --native-root,
--probe-sha256, --manifest-sha256, --expect-sha256 and --expect-revision.
Add --request for study-capture with a new receipt path; study-recompute
takes the exact original fictional request from the receipt, then requires
byte-identical fresh output. Choices include the legacy airway support set,
the neutral COPD support comparison and the neutral COPD checkpoint audit.
Executable and data bytes are checked and copied to a fresh private
directory before use. This requires a standalone Pulse probe that resolves
its linked libraries without a sibling directory or the caller's environment.

Byte-identical recomputation means the entire study output was reproduced
from a fresh initialization. It does not claim that a native checkpoint
restores exactly or that treatment effects are clinically validated.

### Same fictional asthma window, two separate engine runs

Use the neutral asthma-grid-v1 model with a fictional profile and the
parameters onset-ms, withdrawal-ms and model-coefficient. Include zero,
both boundaries, and a later sample on the declared 100 ms grid (up to 60
simulated seconds). The local API offers either explicitly named engine or
the authenticated independent/run route when both native builds are
configured. The latter returns the two separately identifiable outputs
unchanged. Each engine runs a new no-event reference and its own native
asthma action, with observations taken before applying or withdrawing that
action. Native saturation, heart/respiratory rates and tidal volume are
reported with units and clocks. Nothing is averaged across engines.

The shared number is a model input rather than a clinically equivalent
severity across engines. Withdrawing the modeled action is not treatment
or a promise of recovery. The corresponding vendor algorithms are
documented in the [Pulse respiratory methodology](https://pulse.kitware.com/_respiratory_methodology.html)
and the [BioGears respiratory methodology](https://www.biogearsengine.com/documentation/_respiratory_methodology.html).
The verify-asthma-grid.py verifier compares independent C++ executions with
the neutral API on two fictitious profiles; differences are technical
results, not calibration or ranked model fidelity.

### Fictional ambient-temperature course with native thermoregulation

For model ambient-temperature-course-v1 send one synthetic profile, the
sampled onset-ms and return-ms, and one nonzero signed ambient-delta-degc
within the research fixture bounds. Pulse runs a new no-change reference
and an independently initialized native environment stimulus. Its ambient
temperature is measured before each action, altered through the vendor's
environment-condition append action, and returned to the run's original
observed ambient value. Core and skin temperature and signed convective
heat loss are actual Pulse outputs; °C and W are not interchangeable.

The verifier compares both CLI and HTTP to the native branches and checks
the expected direction of convective response for its mild synthetic
inputs. Returning ambient conditions does not reset body state or prove
that a physiological trajectory has recovered. This is not a clinical
temperature, exposure, or treatment model for individual decisions.
See the [Pulse environment methodology](https://pulse.kitware.com/_environment_methodology.html)
and [energy methodology](https://pulse.kitware.com/_energy_methodology.html)
for vendor scope and model assumptions.

### Check the configured native study before running it

The request-check command only checks the Rust declaration. To see whether
a specific declared study also exists in the configured executable, pipe
the same input to study-check-stdin PROVIDER [PROBE LOCAL_ROOT]. The
authenticated local HTTP equivalent is POST provider/study-check, with
the same input envelope as the run endpoint. For supported study schemas
this reads the installed probe's explicit driver inventory, compares its
revision with the probe identity and, where needed, checks the pinned
showcase. It never initializes a simulation. An old binary can have the
right vendor revision yet lack a particular SimuMonde bridge.

A request without a configured probe reports native-disabled. A configured
probe that cannot prove its inventory reports native-unavailable. When
a proven inventory omits the requested driver, it reports
native-driver-unavailable. A required optional showcase that is absent or
does not match reports native-showcase-unavailable. Even an installed
contract does not promise that a simulation will complete or that its
output is scientifically or clinically valid. For the shared asthma
comparison both configured probes must prove the driver before either is
asked to simulate. There is no fallback to another driver or engine.

### Fictional pulmonary shunt with explicit gas and circulation channels

The neutral pulmonary-shunt-window-v1 model accepts one fictional profile,
onset-ms, withdrawal-ms and model-coefficient plus the aligned sample grid.
Pulse independently initializes one no-event reference and one native
pulmonary shunt action. Samples at action boundaries precede the action.
The solver returns oxygen saturation, separate arterial and venous oxygen
partial pressures, arterial carbon-dioxide partial pressure and cardiac
output. A model coefficient is not a measured shunt fraction, nor is a
withdrawn action a promise that the preceding physiological state returns.

This exposes only the vendor's bounded, noninfectious fictional scenario. It
does not estimate patient oxygen delivery, diagnose the source of a shunt,
recommend treatment or validate predictions against a population. See the
[Pulse respiratory methodology](https://pulse.kitware.com/_respiratory_methodology.html)
for model assumptions. The independent verification compares each channel
from direct C++ runs against results from the neutral CLI and local HTTP.

### Native exposure observations for the optional inhaled teaching preset

The neutral inhaled-exposure-study-v1 input takes just a fictional profile,
a sampled fixture-ms, and its observation grid. It does not accept a
compound, dose, route, equipment or care setting from the request. The
existing hash-pinned upstream inhaled teaching action and its breathing
maneuver run together in a fresh Pulse simulation. The separately
initialized no-fixture branch observes the same grid. The API reports
native plasma concentration and the native mass in blood and tissue as
three distinct channels. The token "-" means unavailable, never zero.

These observations characterize what the vendor's pinned simulation
produces, not absorption or treatment efficacy in real people. There is no
drug-versus-maneuver outcome attribution, no dosing evaluation, and no
clinical calibration. See the [Pulse drugs methodology](https://pulse.kitware.com/_drugs_methodology.html).
Open Systems Pharmacology PK-Sim/MoBi has a separate
[batch and qualification workflow](https://docs.open-systems-pharmacology.org/shared-tools-and-example-workflows/qualification);
this probe does not run or integrate it.

Offline evidence also accepts the neutral fictional models
`ambient-temperature-course-v1`, `pulmonary-shunt-window-v1`, and
`inhaled-exposure-study-v1`. Their receipts check both complete observation
grids, the requested action boundaries, fixed units and agreed pre-action
values. Missing exposure channels remain missing; they are not substituted by
zero. These captures require a matching locally installed optional native probe
and trusted artifact digests. `verify` does not run either binary and does not
prove the origin or physical validity of a receipt. `replay` recomputes from
initialization and compares the complete result bytes; it does not restore a
live patient state. The exposure clip remains a pinned nonclinical fixture, not
a configurable dosing or efficacy study.

A private recipient kit can carry the GNU/Linux x86-64 API archive and the
exact Python helpers at the same Git revision. On the build machine, build the
existing API runtime for the exact revision, then run
`python3 scripts/p01-offline-kit.py build --runtime API.tar --runtime-sha256 TRUSTED_RUNTIME_SHA --expect-revision REV --output kit.zip`.
Give the recipient the kit digest and revision separately via a trusted
channel and the bootstrap script from a trusted source. With that script, use
`verify kit.zip --kit-sha256 TRUSTED_KIT_SHA --expect-revision REV` or
`extract kit.zip --kit-sha256 TRUSTED_KIT_SHA --expect-revision REV --output-dir NEW_DIR`.
Both commands verify the exact bytes before writing or loading any included code.
Extracting does not install or run the API: run the verified
`scripts/install-p01-api-runtime.py` from the extracted kit with its nested
runtime archive, trusted runtime hash and revision. Native studies still
require an independently supplied trusted Pulse probe and technical data.
The kit does not contain these vendor assets or imply clinical suitability.

The opt-in `fibrosis-exercise-factors-v1` route uses Pulse's existing
pulmonary fibrosis initialization and normalized exercise action. It runs
four independent arms: plain/rest, plain/exercise, fibrosis/rest and
fibrosis/exercise. The shared input specifies a fictional profile, initial
model coefficient, sampled exercise window and normalized exercise level.
The initial coefficient is not a clinical stage. Within each initial
condition the exercise arm is compared to its own matched rest arm.
No fibrosis progression, treatment effect, or clinical prediction is
calculated. Native gas pressures, saturation, cardiac flow and pulmonary
ventilation are distinct channels. The adapter refuses missing native
support or a different provider before simulation.

The opt-in `fibrosis-exercise-workload-v1` variant adds sampled workload
evidence to the same four-arm design. It preserves the previous exercise API
and requires a local Pulse probe advertising `fibrosis-workload`. Requested
exercise, realized fraction of the model's maximum work rate, and achieved
fraction of the command are separate columns; a dash marks no achieved
fraction reported outside the active command, not a measured zero. The
boundary samples still precede actions: onset shows the state before the
command; withdrawal shows the state just before removal. Metabolic power is
read directly from Pulse in watts, never substituted for external ergometer
watts. The preflight and receipt explicitly withhold numerical comparison
against external cohorts: matching the external mechanical protocol is not
established. No progression, treatment effect, or clinical validation is
inferred.

The separate neutral route `fibrosis-support-study-v1` uses one fictional
initial fibrosis coefficient and an input-defined sampled support boundary.
It restarts the same initial model independently for no support and two fixed
Pulse actions: the default virtual oxygen action and the pinned inhaled
teaching clip. The latter includes a breathing maneuver and is not an isolated
drug effect. Both actions are fictional engineering presets; the request
cannot select a compound, dose or device setting. An installed probe without
the pinned upstream fixture is refused before simulation. Compare reported
trajectories and action receipts, not patient benefit or treatment efficacy.

The separate neutral route `fibrosis-support-restore-audit-v1` runs the fixed
fictional oxygen action and audits one later, explicitly sampled in-memory
Pulse serialization and restore. It compares recorded observations with the
uninterrupted original at identical requested offsets. It emits each channel's
maximum absolute difference in that channel's unit and first bit-different
sample, including the simulation clock. A dash means no difference was observed
in the checked samples only. This is not a portable saved state, a tolerance
decision, or a claim of exact replay or clinical suitability. The audit never
accepts or returns checkpoint bytes.


The separate route `fibrosis-process-restore-audit-v1` runs the same fictional
fixed-action audit with capture and resume in different local Pulse processes.
The first worker continues the original timeline and privately returns a
bounded capture to its Rust parent. Rust checks the original transcript before
sending the captured bytes to the second worker, then checks the provider
version, cut, native step and identical sample grid for the comparison. Neither
HTTP nor stdin request documents accept state bytes or a file path; responses
expose only the byte count and deviations. This measures a process boundary,
not a documented interchange format, durable storage, or exact replay.

The independent `sinus-rhythm-transition-v1` experiment uses Pulse's existing
sinus rhythm changes, as in its pinned `NormalSinusToSinusTachycardia.json`
vendor scenario. Configure the fictional adult profile and sampled onset and
reset times. One Pulse worker receives the fixed model transitions and an
independently initialized worker receives neither. Both report rate, cardiac
output, mean arterial and central venous pressures, stroke volume, saturation
and the rhythm category read from the engine at each sample. Commands follow
boundary samples and do not determine the observed category; a normal-sinus
command is neither a therapy nor a promise of immediate normal rhythm. No
ECG, patient diagnosis, or treatment input is supported.

The private offline kit supports receipts for `fibrosis-process-restore-audit-v1`
and `sinus-rhythm-transition-v1`. Receipt verification checks the timeline,
signals and stated limitations without running the native provider.
`study-recompute` then runs the exact fictional request again with the trusted
local provider and technical manifest. Byte equality here means freshly
recomputed observations, not equality of continuous and resumed native
states. To exercise both from a clean extracted kit, use
`verify-offline-native-studies.py` with the trusted kit, installed-runtime
archive, probe and technical-manifest digests and the exact source revision.
No vendor data or native state is bundled or distributed.

Use `fibrosis-workload-support-v1` to compare two fictional simulator runs
with the same initialized fibrosis coefficient, profile, exercise command and
sample times. The independent reference receives no support; a fixed virtual
preset is introduced in the second run after the onset of exercise. Sample
both arms at each boundary before issuing that boundary's command. Withdrawal
of exercise is not withdrawal of the support preset and does not reset the
modeled state. Observations include realized workload and metabolic power, not
external ergometer watts. The API accepts no drug, dosing, device setting or
clinical treatment plan. A difference within this preset tells us about this
paired model experiment, not treatment efficacy or patient response.

Use `simumonde-pulse-api-probe experiment-contract` to discover the neutral
request envelope and required parameters of available *declarations*. Supply
one registered model ID to see only that model. The same bytes are available
via authenticated loopback at `GET /v1/synthetic/experiment-contract` and
`GET /v1/synthetic/experiment-contract/MODEL-ID`. This operation never
opens a native engine and never marks it installed or ready. The model
parser checks model-specific ranges and timeline, and the separate configured
`study-check` call verifies whether a selected local provider can execute
the requested study. No fallback or implicit medical capability is inferred.

A `simumonde-fictional-native-timeline-v1` request composes the existing
Pulse exercise, shunt-model and fixed virtual support controls in one live
fictional scenario. Provide the profile row, one `initial-fibrosis` model
coefficient (zero admits no such initial condition), then a strictly ordered
set of `command<TAB>time-ms<TAB>control<TAB>value` rows, then the
`sample-ms` rows. The only controls are `exercise-level`,
`shunt-model-coefficient`, and `fixed-virtual-support` (whose value must be
a dash and which can occur at most once). The first two may be set to zero.
All commands must be sampled before applying them and the final sample must
follow the last command. The first state and all later states belong to the
same provider within each arm. The independent reference executes none of the
commands, and starts from the same fictional profile. The API reports control
acceptance, observed output and modeled workload separately; the mixed
comparison does not measure isolated efficacy. No arbitrary disease, drug,
dose or device setting is accepted.

Authored timelines are also accepted by the private offline kit and can be
captured, checked without loading a provider, and recomputed from matching
trusted inputs. Offline verification checks that every command and each
sample match the authored request, that the independent reference issued
no commands, and that both arms match through the first action boundary.
It does not infer a treatment effect from the mixed program. Use
`verify-offline-native-studies.py --study authored-timeline` with the exact
kit and local provider to qualify that path after a fresh installation.

To compare a completed shorter authored study with a new longer study
captured using the same offline binaries and technical inputs, run:

```sh
python3 p01-study.py timeline-extension PREFIX_RECEIPT.json \
  --extended-receipt LONGER_RECEIPT.json \
  --receipt-sha TRUSTED_PREFIX_SHA256 \
  --extended-receipt-sha TRUSTED_LONGER_SHA256
```

Supply the expected hashes through a separate trusted channel. The check
does not execute either engine. It refuses a changed profile, initial
state, already sampled grid, or command at or before the old frontier.
It then compares the recorded observations on both arms bit-for-bit up to
that frontier. Matching values support a bounded check of the records,
not whether a live engine independently ran either record, whether hidden
state was equal, or whether a native checkpoint can be restored. It
never estimates efficacy or adds any supported clinical scenario.

To **recompute** an extended trajectory and obtain a new receipt in one
operation, use `timeline-extend PREFIX_RECEIPT.json --receipt-sha
TRUSTED_PREFIX_SHA256 --request LONGER.tsv --output UNUSED.json` plus the
same explicit `--rust`, `--pulse`, `--data` paths and exact
`--rust-sha`, `--pulse-sha`, `--manifest-sha` digests used for capture.
The longer request must keep all earlier sample boundaries and controls
through the prior final observation. A missing qualifier is not inferred.
The original pinned inputs and operator-supplied longer plan are checked
before starting the selected native process. The model starts from its
original input, not a loaded snapshot. The new receipt is created only
after both full sampled prefixes agree; mismatches and occupied output
paths leave existing files intact. Outputs are fictional, not evidence
of treatment efficacy or restoration of native hidden state.

For a vendor regression check distinct from the user-profile APIs,
`verify-upstream-sinus-archive.py` compares the pinned Pulse synthetic
`StandardMale` rhythm protocol to the matching archived vendor CSV at eight
exact timestamps and six columns. Provide the original local scenario JSON,
archive, trusted native probe digest, and technical data root. The verifier
checks the pinned Git-origin scenario/manifest/profile digests and the
upstream archive SHA-512 before reading it. It compares each archived cell
at its own printed decimal precision, not at a clinical tolerance, and
does not extract or redistribute the archive. The fixed synthetic fixture is
available only as a developer-native verification command; it never
supplies a default profile to the user-facing API.

The upstream [Pulse verification description](https://pulse.kitware.com/_f_a_q.html)
explains why archived vendor traces are used. Matching them is a regression
check against the same engine, not independent evidence about patients,
treatments, or the fidelity of combined model conditions.

### Optional Pulse oxygen-cycle snapshot experiment

`prepare-oxygen-cycle-experiment.py` accepts a trusted local checkout at the
pinned Pulse revision and creates a new, separate source directory. Compile
the overlay from scratch (the Protobuf schema changes) and compile the local
native probe twice, once against the unchanged provider and once against the
experimental library. The source receipt is not a build receipt or evidence of
a repaired simulation. This does not switch the configured provider.

`verify-oxygen-cycle-experiment.py` accepts the two expected local executable
hashes and the pinned technical data. It compares uninterrupted simulation,
same-process restoration, fresh-process restoration, and compatibility with
the old snapshots on two fixed fictional regression profiles. Native snapshots
are passed only between local children, not packaged, saved as artifacts, or
accepted by the public API. Old snapshots can be readable without being
exactly resumable. An empty set of differences is limited to the reported
samples and signals. It is not a general determinism guarantee, a patient
result, or evidence of clinical fidelity.

The optional `--matrix` mode of the oxygen-cycle verifier also accepts
two to six operator-authored **fictional** cases. The TSV begins with
`simumonde-fictional-oxygen-cycle-matrix-v1`; each following line uses
`case, case-NN, sex-model, age, height-m, mass-kg, model-coefficient,
support-ms, cut-ms, sample-ms...`, separated by tabs, with no free text.
`fixtures/oxygen-cycle-fictional-matrix.tsv` provides six reproducible fictional cases.
The sequence uses only the existing fixed virtual support. The report
separately lists differences on the original engine, legacy snapshots,
new snapshots in the experimental build, and the two uninterrupted
runs. Exit success in matrix mode means the observations were computed
and bound to the input, not that every sample matched or that other
checkpoints are safe to replay. It returns no clinical recommendation.

Use `--candidate-layout pinned-worktree` only for a locally rebuilt,
SHA-pinned patched executable that retained the pinned upstream short
revision in its headers. The default `source-export` still requires an
empty candidate revision. This never selects or changes the runtime
provider. The verifier checks the complete native event order, clock,
boundary, and restored byte count before comparing numerical samples.
When a matrix is supplied, optional `--require-sampled-repair` exits 3
if any case does not show a pristine difference and matching candidate
same-process, fresh-process, and uninterrupted samples. A legacy state
may parse and still differ; the compatibility receipt never admits it
as an exact restart or exposes a checkpoint-input API.

The private `p01-offline-kit.py build --with-sampled-replay` variant
contains the exact Rust API archive, trusted verifier sources and the
repository-authored fictional regression matrix. It contains no Pulse
executable, data, checkpoint or patched vendor source. The corresponding
`verify` and `extract` commands require the same flag, a trusted kit SHA
and exact revision. With no native arguments, the extracted
`scripts/run-sampled-replay-kit.py KIT --kit-sha256 SHA --expect-revision REV`
only installs the checked local API in a disposable directory and checks
its declared contract. With `--execute`, provide both native executable
paths and their trusted SHA-256 digests, the pinned data directory, and
an explicit `--candidate-layout`. The output is a bounded qualification
of the included fictional matrix only, not a checkpoint or distribution
authorization. To run it with local assets, use GNU/Linux x86-64.



### Four-arm fictional model comparison

The local Rust probe accepts `fictional-factorial-check-stdin` and
`fictional-factorial-run-stdin /absolute/probe /absolute/data`. Use the
existing fictional timeline TSV shape with the header
`simumonde-fictional-native-factorial-v1`, one nonzero exercise command,
then one fixed virtual support command without settings. The sampling grid
must include both command boundaries, a sample between them and at least two
after the second boundary.

The four independently initialized arms are no command, exercise only,
fixed virtual support only, and both. Observations are compared on the
same clock and must match bit-for-bit up to the relevant shared command
boundaries. The result gives native observations and paired differences,
including the difference between the support contrast with and without
exercise. This quantifies interaction **inside one fictional model**, not
causation in patients, treatment efficacy, or a recommendation. There is
no HTTP route or mixing of engines in this candidate.

The four-arm request is also accepted by the existing software-only P01
kit's `study-capture` and `study-recompute` operations with an explicitly
trusted local Pulse provider. The receipt includes input and provider
identities; the independent verifier checks the time grid, observations,
shared prefixes, signed contrasts and scientific scope without opening
a provider. Recompute reruns from inputs, not from a checkpoint. To test
that installed path on a fresh unpacking, use the existing
`verify-offline-native-studies.py --study four-arm-factorial` case.

The factorial plan accepts either order of the two activations. It may
also contain a final exercise command of zero, after both activations,
with a sampled combined interval before withdrawal and at least two
samples afterward. This command does **not** withdraw virtual support.
The four histories remain distinct after the command. No forced reset
or return to a baseline is assumed. The verifier checks the shared
prefix of support-only and combined arms up to exercise onset as well
as the corresponding prefix for exercise-only and combined arms.

### Optional multi-condition native training comparison

`cardio-renal-pulmonary-check-stdin` only checks the strict fictional
request. `cardio-renal-pulmonary-run-stdin /absolute/probe /absolute/data`
requires a locally provisioned Pulse driver that reports this exact contract.
The request has the header `simumonde-fictional-cardio-renal-pulmonary-v1`,
an adult fictional `profile`, an `initial-model` line (pulmonary model
coefficient, left renal model coefficient, right renal model coefficient),
an `exercise-window` line (start ms, stop ms, bounded modeled effort), and a
shared set of `sample-ms` lines. Fields are separated by tabs. Both commands
are sampled before application, with at least one active and two later samples.

The reference, pulmonary-only, renal-only and combined arms initialize
independently, then run one identical exercise schedule. Elapsed times align;
initial physiological outputs need not match. Observations from the heart,
lungs and kidneys are from **one native engine**, not blended provider
outputs. A reported numerical contrast is only a comparison inside the
selected model. The two coefficients are not severity stages or actual
arterial narrowing; the combination is not clinically validated. No medical
profile calibration, dosing, therapy, prognosis or prediction is exposed.
An unavailable required native observation causes an explicit refusal.

The two renal circuit diagnostics preserve the native signed values.
In the pinned source the filtration getter sums two signed filter-path
flows, and the reported urinary getter uses an averaged sum of ureter
path flows. Both are identified as native diagnostics, not observed
kidney function. The result explicitly counts negative samples for each
arm. Negatives are not silently clipped, replaced, or interpreted as
clinical filtration or production. Detection of one such result does
not establish which real physiology, if any, the engine approximates.

The optional native `--cardio-renal-cycle-audit` development probe
samples signed renal path diagnostics at each 20 ms engine step, for a
bounded fictional window of at most 30 seconds. It tags rising
`StartOfCardiacCycle` events from the engine. The reducer
`renal_cycle_diagnostics.py` excludes incomplete initial and final
fragments, reports the signed means and a left-hold integral for each
closed model cycle, and separates cycles crossing an exercise command.

This diagnostic neither fixes nor hides negative model values. The
dense verifier compares the exact same signal values on an independent
sparse run at common timestamps. Differences or averages are not
evidence of healthy/pathological kidney function, and are not presented
as measured filtration or urine production.

`--renal-path-decomposition` is a separate private diagnostic. At
each native tick it emits the two signed glomerular filter paths and
the provider's total in mL/s before any conversion. The independent
verifier checks the exact sum, aligns the other native trace in mL/min
and counts ticks at which opposite signs reduce the net sum. A
nonpositive total does not imply both native sides were nonpositive.

The computed forward-only and reverse magnitudes are arithmetic
diagnostics, **not** transported amounts of a substance or measured
kidney function. In the pinned Pulse source, the glomerular transport
routine skips a negative path before applying its concentration,
filterability, unbound fraction and availability logic. This audit
does not rerun or replace that logic, change the circuit, or certify
a patient outcome.


### Sampled multi-condition checkpoint diagnostic

The private native `--cardio-renal-restore-audit` adds a sampled interior
checkpoint time after the exercise coefficient and before the sample grid.
A checkpoint exactly at onset or withdrawal is refused. The control schedule
is applied to both branches where it remains in the future; an active
command at the checkpoint is not replayed manually. The original process
continues while a second Pulse engine restores the serialized state.
The audit observes both at the same elapsed clock and records the checkpoint
size without saving or distributing any snapshot.

Use `verify-cardio-renal-restore.py` with expected binary fingerprints and
the provisioned native input assets. It compares the unaffected baseline
against an independent fresh run and reports signed-channel or other
residuals with their first sampled mismatch and maximum absolute magnitude.
Numerical difference counts preserve signed zero. Optional prior binary
input independently verifies that the pre-existing sparse path did not
change. The diagnostic covers only the requested times and profiles.
It does not qualify exact native recovery, health outcomes, nor clinical
interpretation of signed renal paths.


An optional pair of experimental probe path and expected digest runs
the exact same checkpoints in a second isolated build. The comparison
cannot call a checkpoint repaired if the uninterrupted reference changed.
With `--require-sampled-repair`, exit status 3 means no demonstrated repair
under these bounds, or a remaining/new mismatch; the report still retains
the evidence. Success applies only to the six sampled fictional cuts.
It is not a request to change the configured provider, adopt the patch,
qualify old snapshots, or infer a medical outcome.


The private `verify-cardio-renal-fresh.py` additionally passes each bounded
checkpoint in memory between independently launched processes, compares the
restored clock and every reported sample to the uninterrupted trace, and
requires all commands strictly after the cut to occur in order. It retains
both pristine and experimental observations and does not qualify public
snapshot input, snapshot interchange, or general exact recovery. Snapshot
bytes are neither written to disk by the verifier nor published.


`verify-cardio-renal-foreign.py` compares a pristine and experimental
binary in both transfer directions. Exact-path transfer binds the original
binary, local asset manifest, bytes and full authored request before any
worker can run. A separate local diagnostic explicitly crosses that
boundary and records refusal, sampled differences, or sampled agreement.
Even the last outcome is not declared portable and does not permit the
same snapshot through the exact path. No binary swap or state export occurs.

The same four-arm comparison also accepts the neutral model identifier
`cardio-renal-pulmonary-v1` through the authenticated local standard API
and `request-stdin`. The neutral coefficients are
`pulmonary-coefficient`, `left-renal-coefficient`, `right-renal-coefficient`,
`onset-ms`, `withdrawal-ms`, and `exercise-level`. Pulse is the only
declared provider for this model. The `check` response is declarative;
`study-check` checks the exact installed native contract without initializing
a model; `run` is refused if the required native executable is unavailable.
The results are the same bounded fictional measurements as the dedicated
entry point, not a medical model of every disease or treatment.

For this model, add ordered `observe<TAB>signal-id` lines after the
model parameters and before the samples. Omit them to preserve the
full legacy result. The authenticated preflight lists only the selected
signals and their units; the result preserves those native numbers
and four-arm arithmetic in the requested order. Unsupported, duplicate
or misplaced selections are rejected before the native run. Projection
changes the returned observations, not the numerical model, the native
calculation, or the interpretation of a signed circuit diagnostic.


The private installed P01 kit can also capture an authored
`cardio-renal-pulmonary-v1` job. This includes the ordered observation
projection. The offline receipt verifier checks the model input, four
branches, sample times, units, signed diagnostic counts and exact contrast
arithmetic without running any native program. A separate recomputation
with the same trusted binaries and assets checks the full bytes. Receipt
integrity is not proof of origin, a native checkpoint, or clinical validity.

The separate neutral model `cardio-renal-preset-v1` compares a fixed
virtual preset against no preset, both in the reference initialization
and the combined fictional initialization. It uses the same exercise
window in all four independent arms and one extra author field,
`virtual-preset-ms`, at an existing interior sample distinct from exercise
onset. The author cannot set a device, flow, dose, or treatment. The
boundary observation is taken before the preset, and each no-preset/preset
pair must agree up to that boundary. The result labels only the provider's
numeric contrasts, not expected effects for patients.


The installed offline job flow also admits the fixed virtual preset as
its own model. Offline verification checks that output identifies the
same authored boundary and that each pair shares its identical prefix
through that sample, including when a forged receipt has a correct hash
and otherwise consistent arithmetic. Native recomputation still requires
the same independently verified executable and data environment.


For two to four authored multiphysiology jobs, the installed private flow
supports `p01-study.py batch-plan batch.tsv --case first first.tsv --case
second second.tsv`, then the installed helper's `study-batch-capture`
with `--batch batch.tsv`, trusted paths and a new receipt path. The whole
plan is checked before any case starts; only a complete result is
published to the requested local path. `p01-study.py batch-verify` does
not need native executables. `study-batch-recompute` uses the installed
helper and same trusted native assets. No clinical use, cross-build
checkpoint, or public batch service is implied.


`p01-study.py batch-export receipt.json --include-case first --signal
cardiac-output --output observations.tsv` exports the requested rows
from a verified batch without starting a solver. A signal absent from
any selected case is refused, rather than filled in. The TSV preserves
the original numbers, units and authored order and distinguishes native
model values, within-model arithmetic and signed circuit diagnostics.
The `--output` destination must not exist. This is data export for the
bounded fictional model, not an outcome report.


Installed jobs cap worker output and diagnostics and have bounded
execution deadlines. On Linux, timeout stops the private worker
process group as well as preventing any receipt from being written.
The runner rechecks the verified images and manifested assets after
each case; partial results, changed inputs and unexpected diagnostics
do not produce a valid receipt.


For two installed-study cases that differ only by a virtual preset time,
`p01-study.py batch-contrast receipt.json --earlier-case first
--later-case second --output contrast.tsv` checks matching profile,
model coefficients, exercise input, times and selected signals. Unchanged
controls must agree throughout, and all paired values must agree through
the first command boundary. This exports numeric later-minus-earlier
values for an identical fictional model, without starting a solver,
ranking alternatives, or inferring a treatment effect.


For a local throughput check, the optional development command
`--cardio-renal-preset-timing` adds one steady-clock footer to the normal
trajectory. It separates initialization, time spent advancing the engine,
and the remaining native time up to emission. The verifier measures
wall time including subprocess overhead and rejects any changed
trajectory or mismatched native step count. The two samples per case
are only observations on the current host, not a real-time guarantee or
a performance claim about supported platforms.


### Authored pulmonary model perturbation and a fixed virtual control

A separate local document schema,
`simumonde-fictional-native-shunt-factorial-v1`, uses the existing
`fictional-factorial-check-stdin` and `fictional-factorial-run-stdin`
commands. Supply a fictional adult profile and the supported initial
model coefficient as for the exercise factorial. With this schema use
one positive `shunt-model-coefficient` command, one
`fixed-virtual-support` command with the literal argument `-`, and
optionally one later zero shunt coefficient. The sample grid must
cover the separately active interval, any withdrawal boundary, and
at least two later measurements. The zero command only withdraws
the authored coefficient; it does not withdraw virtual support.

One independently initialized native process runs each of the four
branches. Only matched model differences are returned. The native
model responds over time to the externally authored perturbation; it
does not infer how a disease progresses in a person. The fixed control
accepts no treatment data, adjustable equipment settings or dosing.
Preflight does not run the model. The output has its own schema and
separate labels from the exercise comparison.

The private offline kit can save and recompute two to four such
requests. Its `batch-export` command can extract selected signals from
a checked local receipt, retaining the four native outputs, four
paired contrasts, and their interaction separately. Export does not
execute a solver or establish clinical predictions. See
`verify-fictional-factorial.py --shunt` for two input-driven Linux
reference checks against direct native calls.

For an optional local comparison of latency, the separately named
`fictional-factorial-two-workers-stdin` uses at most two isolated cold
native children at a time. It does not change standard API execution,
share a patient state, or reuse a checkpoint. The two-worker form must
match the regular serial receipt. Exact throughput, overhead and any
speedup depend on the machine and experiments; this is not a real-time
guarantee.

### Checking a private GNU Linux compatibility target

The optional source tool `scripts/check-p01-linux-abi.py` inspects
pinned local Rust and native Pulse binaries with GNU `readelf`. It
checks that the separately supplied loader and four GNU shared
objects provide every required version namespace throughout their
dependency graph. It does not load either executable, certify every
symbol, install libraries, or qualify an operating system.

For an actual fixed fictional reference run,
`scripts/run-p01-linux-abi-smoke.py` loads those exact operator-supplied
objects in a temporary directory, independently checks the runtime
lookup paths, and executes the Rust and Pulse pair on one approved
fixture. Supply the trusted input-manifest and known result digests.
No system file changes. This only tests the compatibility of the
selected GNU userspace libraries on the actual host kernel; it does not
test a complete Ubuntu/Pop installation or a different computer. No
vendor libraries or assets are included in these scripts.

### One local request envelope, distinct model scopes

Use `local-study-catalog` to see the explicit engine IDs, input family,
and number of operator runtime arguments. The catalog is only a declaration;
it does not assert an installation works. To check a request without
starting a native engine, use `local-study-check-stdin`. The first
two lines are `simumonde-fictional-study-router-v1` and
`engine<TAB>ENGINE-ID`. A blank line separates them from the complete,
existing payload for that engine. The run command uses the same bytes,
with the exact local runtime arguments for the selected engine family.
It retains the existing checked payload below a versioned outer receipt.

The physiological providers accept the fictional-experiment envelope,
PhysiCell accepts only its bounded tissue seed assay request, and the
OSP bridge accepts only its anonymous fixed reference request. The optional
RoadRunner route accepts only the bounded inert-exchange numerical
document; it never loads arbitrary SBML or combines provider outputs.
Unknown or mismatched routes fail without fallback or state coupling.
This is a local tool, not a medical model service. The integrated
neutral core still depends on none of these optional engines.

### One installed study interface without bundling the engines

The separate source-only kit flavor `--with-study-router` installs the
exact Rust adapter but does not include any external engine, runtime,
experimental XML, scientific data or compiled library. The earlier
kit flavors retain their own membership and verification. Use
`scripts/run-local-study-kit.py` with the exact source revision and
known trusted kit digest. Without a request it returns only the
installed catalog. With a request it declares the chosen model without
calling it. Native execution requires `--execute` and the matching
configured operator inputs:

| Selected engine | Operator inputs |
| --- | --- |
| Pulse | native executable and SHA-256; technical data root and manifest SHA-256 |
| BioGears | native executable and SHA-256; the kit creates a fresh work directory |
| PhysiCell | local official sample executable and SHA-256; pinned upstream sample XML |
| OSP SimModel | separately staged pinned native libraries and exact fixture directory |

No vendor content is downloaded. `--receipt` optionally preserves the
result in a new private file without replacing an earlier result.
Physiology, tissue seed-sensitivity and anonymous mathematical
reference results remain separate. This does not grant release rights,
state coupling, or medical use.

The study-router kit can compare **two recorded executions of the same
synthetic request** with `scripts/compare-local-study-receipts.py FIRST SECOND`.
The v2 execution receipts bind the source revision, kit, Rust runtime,
request, selected provider and explicit operator inputs. The command returns
0 for identical output, 1 for a recorded difference, and 2 for incompatible
or malformed receipts. Run the installed workflow twice with distinct private
receipt paths if a reproduction is needed. The comparison itself cannot tell
two actual executions from two copies of one receipt, cannot authenticate the
source of a receipt, and does not verify equivalent in-engine checkpoint
restoration, a complete transitive dependency inventory, or medical validity.

### Recomputable fictional support-window receipts

An authored neutral `copd-support-window-v1` request can be captured by
`p01-study.py capture` with the exact installed Rust binary, native Pulse
probe and technical-data manifest hashes. `verify` does not run either
binary: it checks all three sampled traces, the bit-equal observations
through support onset, and observed selection at each declared boundary.
The withdrawal boundary is sampled before the command; later rows must not
show the selected device. Its absence does not imply physiological recovery.

`study-recompute` starts all three workers again from authored initial state.
Success is exact result-byte equality in the pinned setup, not restoration of
a native snapshot, proof of origin, a medical treatment ranking, or clinical
validation. Receipts contain fictional inputs and sampled outputs, never
native checkpoint or provider data bytes. The kit does not distribute
provider binaries. No patient data or care settings are supported.

The optional local oxygen-cycle verifier also accepts two to four
`--support-window RECIPE CUT_MS` arguments instead of its fibrosis matrix.
Each authored fictional respiratory window supplies distinct observed event,
onset, interior checkpoint, and withdrawal boundaries. Each explicitly
SHA-pinned stock and patched probe is run independently on the untouched
reference and both fixed virtual selections. Compile both probes with
`SIMUMONDE_PRIVATE_COPD_REPLAY=ON`; the normal probe does not expose
this command. The experiment keeps native states entirely in one process
and reports only sampled differences. `--require-sampled-repair` refuses
missing stock divergence, remaining experimental differences, or changed
continuous observations between builds in any of the checked arms.
This does not switch the production engine, certify another checkpoint,
accept patient data, or validate treatment effects.

For the fictional support-window operation only, a refused native execution
may return one fixed code: deadline exceeded, unavailable worker, invalid
native observations, or unmatched baseline. The loopback server and offline
capture use the same classification. No partial numerical trajectory, native
stderr, or receipt is published on failure, and no retry, fallback, relaxed
matching, or clinical interpretation is inferred from a refusal.

On Linux the installed operator commands `study-capture` and
`study-recompute` accept `--parallel-window` for one authored fictional
support window. The operator verifies and copies the same pinned technical
assets to three distinct private roots, then rechecks each copy and both
executables. The three independent model processes share one 120-second
budget and return the same canonically ordered output with the same matched
reference checks. No serial fallback, engine mixing, checkpoint restoration
or partial receipt is permitted on failure. Serial execution remains the
default, batch mode is unchanged, and the optional schedule is marked only
in the operation summary, not in the authored inputs or result bytes.

### Inspect local study runtime requirements without executing a model

Run `simumonde-pulse-api-probe local-study-operator-contract <engine-id>`
with an exact identifier from `local-study-catalog`. The versioned TSV reply
lists runtime arguments in order and distinguishes configured files,
configured directories, and trusted SHA-256 values. Compound routes separate
source bindings from target bindings. It reports names and kinds only, never
current paths, contents or digests. No provider is loaded and no request is
executed; this does not establish that a provider is installed, that an input
is accepted, or that clinical use is supported. Input validation still uses
`local-study-check-stdin`; running the study requires separately trusted
operator bindings supplied to `local-study-run-stdin`.

For bounded worker failures, a POSIX group signal is attempted only for the
worker's own session. If the OS denies that signal, the launcher attempts to
stop the direct child and waits for it only within the cleanup budget. This
is a best-effort fallback, not a guarantee of terminating every descendant
on a constrained host. Denied signals and cleanup wait failures do not replace
the original refusal; a partial trace or arbitrary stderr remains private.

### Catalogue neutre par HTTP local

Les clients autres que le terminal peuvent lire `GET /v1/synthetic/local-study-catalog`
puis `GET /v1/synthetic/local-study-operator-contract/<identifiant-exact>`.
Les octets sont les mêmes que ceux de `local-study-catalog` et
`local-study-operator-contract`. Le serveur local authentifié applique les
mêmes exigences de jeton et d'en-tête Host, n'accepte ni corps ni en-tête
Origin sur ces routes et ne les met pas en cache. Ces déclarations ne
vérifient aucune installation, ne révèlent aucune valeur de chemin et ne
déclenchent aucune simulation. Elles ne qualifient pas un usage médical.

`POST /v1/synthetic/local-study/check` accepte la même enveloppe versionnée
que `local-study-check-stdin` avec le type
`application/vnd.simumonde.scenario+tsv`. Le précontrôle renvoie uniquement
le contrat de la route exacte, sans chercher de fournisseur ni interpréter
la requête comme une demande de démarrage. La limite couvre l'enveloppe
et son document ; les autres routes conservent leurs limites. Aucun point
d'exécution neutre HTTP n'est ajouté par ce changement.

Le point `POST /v1/synthetic/local-study/run-authored-gim` n'existe en
exécution que via le mode distinct `serve-local-authored-gim PORT PYTHON
SCRIPT RUNTIME MODELE CLASSEUR SOURCE_AUTEUR`. L'opérateur fournit le jeton
sur stdin au lancement comme pour `serve-local`. Ce mode IPv4 local se
ferme après la première connexion et ne sert ni les autres routes ni les
autres moteurs. Le cas virtuel fixe et le contrôle sont les seules entrées
autorisées ; les fichiers d'opérateur ne sont jamais acceptés dans le corps.
Il n'y a pas de validation ni d'interprétation clinique.

For a fixed two-profile virtual comparison, a standalone local operator mode
accepts the following tab-separated document on standard input:

```tsv
simumonde-gim-factorial-window-request-v1
profiles	Healthy	T1DM
arms	control	source-event
window-minute	30	180
```

`gim-factorial-window-check-stdin` takes no paths and never starts a model.
With `gim-factorial-window-run-stdin`, supply these five trusted operator
paths in order: Python with the pinned workbook reader,
`run_gim_profile_events.py`, the runtime archive, the source model, then the
workbook. Execution is local and supported only on Linux x86-64. The
request selects an inclusive interval within minutes 0–300; it neither
changes the model nor uses arbitrary profiles or interventions. The reply
contains nine rows: three observers for each within-profile difference and
for the difference between the two profiles' contrasts. In order, the
numeric columns are minimum minute and value, maximum minute and value,
final delta, positive area, negative area magnitude, and net area. The
runtime checks shape, units, range and arithmetic before emitting output.
This is a nonclinical virtual model comparison, not observed patient data.

### Deux profils fictifs en parallèle, en local uniquement

`local-study-panel-two-workers-stdin PROBE DATA_LEFT DATA_RIGHT` accepte la
même requête de panel d'exercice fictif Pulse que la commande séquentielle.
Fournir deux répertoires techniques privés, non imbriqués, ayant le même
manifeste. Vérifier leurs actifs contre un manifeste de confiance avant le
calcul ; l'égalité constatée des manifestes ne contrôle pas chaque actif.

Chaque travailleur réexécute les deux références et les deux intensités de
son profil. Les contrôles et les sorties conservent l'ordre des profils
demandés, sans résultat partiel si un travailleur échoue. L'option ne
modifie pas le mode séquentiel ni le serveur HTTP et ne fait aucun choix de
moteur implicite. Ne pas traiter les sorties comme des prédictions de
maladie ou de traitement.

### Shared fictional COPD comparison: two authored profiles

`fictional-copd-panel-stdin check` validates both labelled synthetic profiles
and the entire common time grid without a provider. Input starts with
`simumonde-fictional-copd-panel-v1`, then two
`subject<TAB>label<TAB>sex<TAB>age<TAB>height<TAB>weight` lines. The remainder
uses the existing fictional COPD support grammar (`initial-shape`,
`exacerbation`, `support`, and `sample` rows). The identifiers are synthetic
labels only. Use `fictional-copd-panel-stdin run pulse-4.4.0 PROBE DATA` with
a separately verified native engine that supports the existing comparison.
The two labelled groups preserve the native study order and outputs,
including a separate reference per profile. No output is published if either
run fails. This entry point adds no progression model or treatment settings
and cannot rank treatments or estimate an actual patient's response.

### One timed experiment on two fictional profiles

`fixtures/p01/fictional-native-timing-panel.tsv` is a fully authored
request for the same headless API and the explicit Pulse 4.4.0 owner.
Use `local-study-check-stdin` to validate it without a model, or
`local-study-run-stdin /absolute/probe /absolute/data-root` to execute it
with the locally verified native probe, sending the file on standard input.
No fallback to BioGears occurs; this study is not implemented there.

The profiles share the sample grid and symbolic support selection. Early
and late withdrawal are run independently for each profile, with separate
native initial state and reference. The output retains the case label,
native revision, clock step and within-profile late-minus-early numbers.
If any arm fails or the native revision, grid or phase differs, no rows
are returned. This verifies model execution for fictional engineering
inputs, not clinical disease progression, drug efficacy or a preferred
intervention. Do not send patient data.

For this panel only, a Linux operator can opt into bounded parallel arms
with `local-study-run-stdin /absolute/probe /absolute/copy-a /absolute/copy-b
/absolute/copy-c` and the same request on stdin. The three folders must
contain independent, byte-identical copies of the verified technical
data, not links or nested folders. Every study starts from its own native
initial state; a maximum of three arms execute together. The normal
one-folder serial invocation is unchanged. No alternate provider,
automatic fallback, result format change, or clinical claim.
