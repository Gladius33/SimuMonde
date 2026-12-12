# P01 : capacités du candidat local et limites de livraison

Ce tableau décrit la portée des essais logiciels, pas une nouvelle feuille
de route ni un changement du [registre V1](SUIVI_ITERATIONS.tsv). Le candidat
reste un moteur de scénarios fictifs. Il n'est pas prêt à prédire l'évolution
d'un patient ou à comparer des traitements réels.

| Capacité | Preuve utilisable | Limite actuelle |
| --- | --- | --- |
| Exécution indépendante | Socle Rust sans interface ni économie ; adaptateur médical local séparé. | Cette indépendance ne valide pas les modèles médicaux. |
| Entrées de scénario | Profil fictif et commandes structurées, vérifiés avant de lancer un fournisseur explicitement choisi. | L'âge, le modèle de sexe et les dimensions du scénario ne constituent pas une calibration individuelle. Les entrées non modélisées sont refusées. |
| Physiologie et comparaison | Moteur Pulse natif sur Linux. La comparaison à quatre branches conserve un contrôle et distingue une différence sous effort d'une différence au repos. | Les contrastes sont propres au modèle et à la grille. Les résultats ne démontrent ni une progression arbitraire de maladie ni un effet thérapeutique. |
| Reprise | La variante expérimentale enregistre l'état du cycle d'oxygène et a été éprouvée sur plusieurs profils fictifs. | Les anciens points de reprise conservent des écarts. La variante ne remplace pas le fournisseur de référence, et l'identité de tout l'état n'est pas garantie. |
| Calculateur externe OSP | Résolution d'une équation inerte via un exécutable local et des bibliothèques provisionnées séparément. | Ce n'est pas un modèle pharmacocinétique de patient, ni un modèle de dose, ni un couplage avec Pulse ou BioGears. |
| Remise du logiciel | Kit privé vérifiable sans lancer de moteur tiers, puis essais facultatifs avec un fournisseur local. | Un kit reproductible ne dispense pas de choisir le périmètre, vérifier les droits et contrôler la réception. Aucun actif tiers n'est livré avec ce kit. |

Au bilan, garder séparés les critères techniques suivis depuis le
démonstrateur, les itérations de développement fusionnées, et la maturité
du moteur médical attendu. Un essai en CI sur Windows ou macOS n'est pas
une preuve que le fournisseur C++ natif y a été exécuté.

### Comparaison de deux programmes numériques inertes

Le catalogue local peut annoncer `simumonde-inert-program-pair-v1` pour
`roadrunner-2.11.0`. L'entrée associe deux documents
`simumonde-inert-exchange-program-v1`, introduits par une ligne `control`
puis une ligne `alternative`. Il faut exactement les mêmes valeurs
initiales et la même grille, puis au moins un intervalle dont les taux
diffèrent réellement. Le précontrôle annonce le début du premier intervalle
distinct sans lancer le moteur.

L'exécution lance les deux simulations indépendamment et vérifie chacune
contre l'oracle des quantités et de l'horloge. Elle refuse des observations
différentes avant la première divergence effective, y compris au moment où
les nouveaux taux sont appliqués après la mesure. Elle renvoie les deux
séries et la différence « alternative moins contrôle » sur la grille.
Aucun état de l'une n'alimente l'autre. Il s'agit d'exemples numériques
sans organismes, maladies, médicaments ni conclusion clinique.

### Profils fictifs avec un état initial déclaré

Le même routeur local accepte un document de référence
(`simumonde-synthetic-condition-scenario-v1`) pour Pulse ou BioGears.
Il ne transpose pas un profil ou un paramètre d'un moteur à l'autre :
le moteur est choisi explicitement, puis ses capacités sont vérifiées.

Le programme et la comparaison conditionnés
(`simumonde-synthetic-conditioned-program-v1` et
`simumonde-synthetic-conditioned-comparison-v1`) sont déclarés pour Pulse.
BioGears ne reçoit pas une capacité de pilotage parce qu'il sait calculer
l'état initial. Dans une comparaison, le profil fictif et la grille sont
communs, l'état reste séparé et les observations précédant la bifurcation
doivent concorder. Il ne s'agit pas d'une simulation validée d'évolution
d'une maladie, d'une posologie ou d'une recommandation de traitement.

Sous Linux x86-64, un exécutable BioGears lié dynamiquement peut aussi être
fourni avec `--biogears-libdir` au kit de route local. Ce dossier de SDK,
fourni séparément par l'opérateur, doit comporter les trois objets exacts
reconnus par le kit. Seuls ces trois objets sont copiés vers le répertoire
privé de l'essai. Ils ne sont jamais incorporés au ZIP. Le reçu distingue
leur inventaire vérifié d'une exécution qui ne déclare qu'un exécutable.
Il ne vérifie pas les bibliothèques système et n'atteste pas que deux reçus
proviennent de deux exécutions. Le précontrôle ne charge aucun SDK.

Le modèle neutre `copd-vertical-proof-v1` lie en une seule demande un
profil fictif, deux états respiratoires normalisés, l'instant d'une
perturbation du modèle et un point de reprise en mémoire chez Pulse.
Le résultat sépare la référence sans perturbation, la trajectoire
perturbée en continu et les observations après reprise. Une différence
observée est conservée et mesurée ; même des observations égales ne
prouvent pas l'identité de l'état complet. Aucun état natif n'est
exporté, aucun réglage de soins n'est accepté, et aucun résultat ne
constitue une prévision clinique.

Pour auditer une reprise fictive hors ligne, utiliser
`scripts/audit-p01-local-replay.py REÇU --receipt-sha256 EMPREINTE` depuis
le kit extrait. Le script ne charge aucun moteur et recalcule les écarts
et le premier point observé qui diffère, sur la grille du reçu.
L'option `--budget` accompagnée de `--budget-sha256` accepte seulement un
budget numérique explicite et borné sur les cinq canaux documentés.
Sans budget, aucun verdict n'est émis. Avec budget, 0 signifie que les
limites numériques sont respectées, 1 qu'une limite est dépassée et 2
que les entrées ne sont pas valides. Une empreinte lie des octets, pas
leur auteur ; ce contrôle n'atteste ni l'état complet ni l'usage clinique.

Pour l'expérience locale de reprise dans un **nouveau processus**, compiler
deux exécutables de test avec `-DSIMUMONDE_PRIVATE_COPD_REPLAY=ON`, l'un
avec le SDK de référence et l'autre avec le SDK expérimental séparé. Ce
mode n'existe pas dans le binaire construit par défaut ni dans le routeur.
`tools/pulse-evaluation/verify-private-copd-replay.py` accepte une matrice
TSV fictive de deux à six cas (exemple dans `fixtures/copd-private-replay-fictional.tsv`),
des chemins locaux et des empreintes approuvées pour les deux exécutables,
la matrice et les données techniques. Le script compare le scénario sans
interruption, la reprise dans le même processus et dans un nouveau
processus. Le point de reprise reste en mémoire et transite uniquement
par les flux des processus privés ; il n'entre ni dans le reçu ni dans
le kit public de simulation. Le résultat ne valide ni des états complets,
ni la compatibilité des anciens points de reprise, ni un usage clinique.

Pour refaire une simulation locale à partir du même document et du même
kit, `scripts/reproduce-local-study-receipt.py check` vérifie le reçu
d'origine et l'identité de la requête sans lancer de fournisseur.
`fresh` exige en plus les mêmes entrées d'exécution explicitement
autorisées et vérifiées. Il repart du document initial, ne charge aucun
point de reprise, et distingue en sortie un résultat observé identique
d'un résultat différent. Il ne prouve pas l'authenticité du premier reçu.
Cette fonction s'applique aux reçus Pulse et BioGears pris en charge.

### Entrée JSON pour un modèle fictif existant

Le kit extrait propose le client local `scripts/local-experiment-json.py`.
Le document versionné `simumonde-fictional-experiment-json-v1` donne un
moteur explicite, le modèle, un profil fictif, les paramètres et la grille
`sample_ms`. Les valeurs décimales sont des chaînes pour conserver leur
écriture ; l'ordre des clés du JSON n'a pas d'effet sur la requête.
`compile` ne démarre rien ; `check` vérifie la requête auprès du
routeur sans démarrer le fournisseur ; `run` nécessite le kit vérifié
et les entrées natives explicitement autorisées. Le routeur garde
l'autorité sur les modèles et les paramètres admis. Cette interface
ne crée ni nouveau modèle ni promesse de validation clinique.

La commande `describe` dresse le catalogue depuis le binaire Rust
vérifié du kit. `describe --model ID` donne les paramètres requis et,
lorsque le moteur les déclare, les observations et unités disponibles.
Une déclaration n'indique ni qu'un moteur tiers est installé, ni qu'un
profil donné est calculable : utiliser `check` sur le document concret.
`describe` n'exécute aucun moteur tiers.

### Reprise de part et d’autre d’un événement fictif

Le modèle `copd-phased-vertical-proof-v1` accepte un point échantillonné
avant, exactement à, ou après l’événement. À l’instant de l’événement,
la mesure et le point de reprise précèdent l’action. Celle-ci est appliquée
séparément à la trajectoire continue et à sa copie si cette copie existe
déjà. Après l’événement, la reprise ne l’applique pas une seconde fois.
Un ancien exécutable qui ne déclare pas ce contrat n’est pas utilisé.

Le reçu et l’audit hors ligne vérifient la phase, l’origine de l’horloge et
les écarts observés. L’état reste interne au processus et peut encore
diverger après restauration. Les coefficients sont exclusivement fictifs ;
aucun réglage de soins, résultat clinique ou équivalence d’état complet
n’est fourni.

### Comparaison de fenêtres de soutien virtuel

Le document `copd-support-window-v1` fixe trois instants observés et
strictement ordonnés : événement fictif, sélection et retrait du soutien.
Chaque exécution conserve une référence sans soutien et deux choix virtuels
intégrés au moteur. Les trois branches utilisent le même profil et la même
grille. Le choix n’intervient qu’après la mesure de début ; le retrait
qu’après la mesure de fin. Les branches doivent concorder jusqu’à la mesure
de début. Après le retrait, l’absence de sélection est vérifiée par le
moteur ; un retour instantané des observations à la référence n’est pas supposé.
Les instants ne sont pas des réglages de soins. Le code n’accepte ni réglage
de dose ni débit, et n’émet aucun classement ni recommandation clinique.

### GNU libc check for a standalone Linux technical kit

The standalone installer now reads bounded ELF loader-version requirements
from its independently pinned runtime archive without starting the payload.
`python3 install-p01-runtime.py host-abi ARCHIVE --expect-sha256 DIGEST
--expect-revision REVISION` reports the GNU libc symbol floor and whether the
current host meets it. Install and smoke refuse an older GNU libc before
writing an installation or invoking the runtime. Windows and macOS do not
use this Linux-specific guard. This check is not a full dependency closure,
operating-system compatibility guarantee, proof of cross-host reproducibility,
or medical validation. Local and CI build identities remain separate.

### Audit de deux constructions du même candidat

Sur la cible native des deux kits, comparer des ZIP dont l'opérateur a reçu
séparément les deux SHA-256 et la même révision Git de référence :

```sh
python3 scripts/compare-p01-builds.py gauche.zip droite.zip \
  --left-sha256 "$GAUCHE" --right-sha256 "$DROITE" --expect-revision "$REV"
```

Le contrôle lit les deux archives canoniques, leurs manifestes et leurs
empreintes, sans extraction ni exécution. Il distingue les membres différents
d'un changement du binaire lui-même et, sous Linux GNU, d'un changement du
seuil GNU libc. Le libellé identique du compilateur ne prouve pas l'égalité
des environnements de construction. Le rapport n'attribue pas la cause d'un
écart et n'établit pas à lui seul la portabilité.

Ajouter `--left-receipt reçu-gauche.json SHA256` et
`--right-receipt reçu-droite.json SHA256` (tous deux ou aucun) pour vérifier
les reçus indépendants d'une installation déjà exécutée. Le contrôle lie
chaque reçu à son ZIP, son archive et son exécutable. Les deux tests fictifs
peuvent réussir sur des binaires différents : ce n'est ni une preuve
d'équivalence générale ni une validation clinique.

### Deux programmes fictifs appariés en JSON

Le client du kit `scripts/local-experiment-json.py` accepte le schéma
`simumonde-fictional-conditioned-comparison-json-v1`. Le profil et l’état
initial fictifs sont communs, ainsi que l’horloge d’observation. Les sections
`reference` et `alternate` portent chacune des objets
`{"offset_ms": 0, "level": "0"}`, avec un premier offset égal à zéro et au
plus huit changements. Le document porte aussi `engine` (`pulse-4.4.0`),
`profile` (les quatre champs habituels), `condition` (objet `model` et
`normalized_input`), `control` et `sample_ms`. Les valeurs normalisées
sont des chaînes décimales de modèle, pas des dosages ni des paramètres
cliniques. Le routeur installé reste seul juge des capacités disponibles.

`compile` ne vérifie que le document et son ordre. `check` vérifie le contrat
installé sans fournisseur ; `run` nécessite les entrées natives locales
épinguillées et exécute deux branches indépendantes. Le résultat doit
correspondre à la grille d’entrée et les observations doivent être
identiques jusqu’à la première divergence effective du contrôle inclus.
Deux programmes équivalents, même écrits différemment, sont refusés.
Ce n’est ni une inférence clinique ni une simulation de traitement.

### Découvrir les schémas JSON installés

`local-experiment-json.py describe-schemas --kit KIT --kit-sha256 EMPREINTE
--expect-revision REVISION` rapporte les familles JSON que client et
routeur installé déclarent tous les deux. La commande ne demande aucun
profil, aucun pilote et aucun actif de fournisseur. Un couple moteur et
schéma présent n’annonce pas que le fournisseur est installé, ni que tout
profil ou contrôle est pris en charge : le contrôle `check` du document
reste nécessaire. Le résultat lie les empreintes des deux déclarations,
la révision et l’exécutable vérifié du kit. `describe --model` demeure la
commande détaillée pour le contrat de chaque modèle individuel.

### Vérifier hors ligne un panneau à deux profils

Dans le kit de route avec vérificateur de reçus, utiliser :

```sh
python3 -B scripts/verify-local-conditioned-receipt.py --panel demande.json resultat.json \
  --document-sha256 SHA_DEMANDE --record-sha256 SHA_RESULTAT \
  --kit-sha256 SHA_KIT --revision COMMIT
```

Le résultat est celui de `run-conditioned-panel`, pas celui de
`check-conditioned-panel`. Le vérificateur recompose les deux demandes
à partir de la source, contrôle l'ordre canonique des profils, le même
environnement natif déclaré et toutes les observations de chaque paire
jusqu'à la divergence du contrôle. Il ne rend rien si un seul profil
échoue. Les empreintes doivent provenir d'une source de confiance ; ce
contrôle ne lance pas Pulse et ne prouve ni l'origine ni l'indépendance
effective des exécutions. Il ne valide aucun traitement ou usage clinique.

### Deux profils fictifs après le retrait d’une perturbation de soutien

Le document `simumonde-fictional-copd-window-panel-v1` réutilise le routeur
Pulse local et prête la même fenêtre abstraite à deux profils fictifs distincts.
Chaque profil a son propre contrôle sans soutien. Le retrait survient après
l’observation au temps déclaré. Les lignes `after-withdrawal` ne commencent
qu’au point suivant et soustraient la fraction d’oxygène observée dans le
contrôle individuel de celle de chaque branche. Le résultat conserve les
valeurs brutes, ne classe pas les branches et ne constitue aucune prédiction
clinique ni comparaison de traitements réels.

### Sensibilité fictive à l'instant de retrait

Le mode local `fictional-copd-timing-pair-stdin check` ne charge aucun
moteur. Il accepte un seul profil fictif, une perturbation normalisée et
une grille commune. La ligne `withdrawal-pair` donne, en millisecondes,
le début de la sélection symbolique puis deux instants de retrait
strictement croissants. La grille inclut ces trois instants et continue
après le dernier. Le mode `run pulse-4.4.0 BINAIRE RÉPERTOIRE` utilise
uniquement l'installation locale fournie séparément par l'opérateur.

Les deux études ont des états natifs séparés. Leurs références sans action
doivent concorder sur toute la grille et leurs observations avec la même
sélection jusqu'au premier retrait inclus. Chaque contraste vaut l'observation
du retrait tardif moins celle du retrait précoce pour le même symbole.
La mesure à l'instant du second retrait précède ce retrait : les lignes
la distinguent de celles pour lesquelles les deux sélections sont retirées.
Aucun classement ni effet thérapeutique n'est fourni. Le modèle est fictif,
ne prend pas d'identité réelle, de médicament ou de posologie et ne valide
aucun usage clinique.

La même opération est accessible via le routeur headless commun. Le client
`scripts/local-experiment-json.py` accepte le schéma
`simumonde-fictional-copd-timing-pair-json-v1` avec `engine`, `profile`,
`initial_shape`, `perturbed_shape`, `event_ms`, `selection_start_ms`,
`withdrawal_ms` et `sample_ms`. L'unique moteur propriétaire de cette
opération est Pulse ; il n'y a pas de repli sur BioGears. Les coefficients
sont des chaînes décimales normalisées, les instants des millisecondes
entières. Le kit installé doit annoncer précisément cette route et le
précontrôle n'autorise aucun argument natif. Le reçu associe le même
document JSON, les octets compilés et les observations ; il refuse notamment
une grille incomplète et une mesure présentée dans une mauvaise phase.
Aucune exposition réseau ni validation clinique nouvelle.

### Vérification des copies privées avant d'accepter un résultat

Le kit recontrôle les fichiers Pulse inscrits au manifeste dans chaque
copie, qu'il y ait un, deux ou quatre espaces de travail. Pour les
fournisseurs avec exécutable ou jeu fictif copiés et épinglés séparément,
il vérifie aussi ces octets après l'exécution. En mode SDK BioGears
explicite, les trois objets attendus sont vérifiés dans la copie privée,
sans accepter un inventaire différent. Un écart refuse le reçu, sans
modifier les entrées originales.

Ces contrôles comparent des octets observés avant et après. Ils ne sont
ni un bac à sable pour du code tiers, ni un audit des bibliothèques de
l'hôte, ni une preuve que les fichiers n'ont jamais changé entre ces
deux observations. Le périmètre des résultats fictifs reste inchangé.

Le client JSON accepte aussi `simumonde-fictional-copd-timing-panel-json-v1`
([exemple fictif](../fixtures/p01/fictional-native-timing-panel.json)).
Deux profils explicitement distincts partagent les mêmes paramètres et
la même grille, puis Pulse compare les deux instants de retrait symbolique
sur des états séparés. Le client vérifie chaque sujet, branche, instant
et phase du résultat. Un précontrôle n’exécute aucun moteur. Ce contrat
ne transpose rien vers BioGears et ne classe ni soins ni traitements.

### Observer les deux trajectoires fictives du panel Pulse

Le routeur Rust accepte explicitement
`simumonde-fictional-copd-timing-panel-trajectory-v2` comme en-tête du
même document TSV. En plus des huit contrastes du scénario de référence,
il rend les observations natives des deux branches pour chaque instant
demandé, y compris les témoins non modifiés. Chaque ligne nomme son
profil, sa branche, le temps natif et la sélection réellement vérifiée.
Les lectures natives ne sont ni interpolées, ni rapprochées entre profils ;
aucune observation partielle n’est rendue si une branche échoue. Le TSV v1
garde son format. C’est une interface technique Pulse pour profils fictifs,
pas une recommandation, une comparaison clinique ou une déclaration de
prise en charge des maladies et traitements réels.
