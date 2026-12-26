# J0 — Variations physiologiques saines selon l’âge

Première matrice documentaire sur G01–G05. Elle ne contient ni paramètres d’implémentation, ni normes cliniques, ni profils fonctionnels qualifiés. L’identifiant V désigne la question à vérifier ; il ne remplace ni une fiche C ni un lien K. Voir [cartographie et registres](P01_CARTOGRAPHIE_ORGANISME.md).

## Index des profils

| ID | Profil | Frontière à expliciter dans chaque preuve |
|---|---|---|
| AGE-00 | Prénatal | Âge gestationnel, circuit placentaire et séparation des compartiments maternel et fœtal. |
| AGE-01 | Transition à la naissance | Temps écoulé depuis la naissance et âge gestationnel à la naissance ; l’état ne se résume pas à un âge civil. |
| AGE-02 | Nouveau-né après transition | Jours ou semaines postnatales ; terme et contexte du protocole à conserver. |
| AGE-03 | Nourrisson | Âge postnatal et, si la référence le fait, âge corrigé ; note sur alimentation ou sommeil selon la mesure. |
| AGE-04 | Enfant | Âge, taille et maturité si documentées ; ne pas convertir un profil adulte. |
| AGE-05 | Adolescent | Distinguer âge et stade de maturation si les données le permettent ; ne pas déduire le second du premier. |
| AGE-06 | Adulte | Documenter la plage exacte et le protocole ; repère initial, non référence universelle. |
| AGE-07 | Adulte âgé | Distinguer la variation observée au sein d’une population saine de la présence de pathologies. |
| AGE-08 | Adulte très âgé | Vérifier les effectifs et la représentativité sur la plage effectivement mesurée ; éviter toute extrapolation implicite. |

Cet index est éditorial. Les tranches n’imposent pas de seuil universel au moteur : chaque source fournit ses bornes et son propre contexte. AGE-01 et AGE-02 peuvent se chevaucher en âge civil mais décrivent des états distincts ; ce ne sont pas deux populations disjointes à compter ensemble.

## Premières fiches de preuve

| ID | Groupe | Variations à distinguer | Donnée repérée et limite |
|---|---|---|---|
| V0001 | G01 / G15 / L06 | Circulation placentaire, changement à la naissance, évolution des shunts | [Nagasawa et coll., mesures échocardiographiques chez des nouveau-nés à terme](https://pubmed.ncbi.nlm.nih.gov/27239325/) : repère sur la fermeture du canal artériel, pas un modèle de toute la transition ni des prématurés. |
| V0002 | G01 / G02 | Fréquences cardiaque et respiratoire au repos selon la maturation | [Fleming et coll., synthèse avec courbes d’âge de la naissance à 18 ans](https://pubmed.ncbi.nlm.nih.gov/21411136/) : distributions de référence pour deux observables, pas mesures simultanées d’une boucle ni preuve de causalité. |
| V0003 | G01 / G02 | Volumes et débits spirométriques selon âge et taille | [Quanjer et coll., étude GLI 2012, 3–95 ans](https://pubmed.ncbi.nlm.nih.gov/22743675/) : référence de spirométrie à effort imposé, pas débit ventilatoire au repos, échange d’oxygène ou courbe de réponse à une perturbation. Aucun usage des coefficients décidé. |
| V0004 | G03 | Variation normale de la filtration rénale à l’âge adulte et avancé | [Données individuelles de trois cohortes, clairance à l’iohexol, 50–97 ans](https://pubmed.ncbi.nlm.nih.gov/32499396/) : repère transversal sur une filtration normalisée, pas trajectoire longitudinale individuelle, preuve de maturation pédiatrique, ni mesure de bilan d’eau ou de sel. |
| V0005 | G03 | Maturation de la filtration après la naissance | Références repérées pour la filtration mesurée à terme ; la concentration urinaire est suivie séparément en V0010. Âge gestationnel, âge postnatal, méthode et unités obligatoires. |
| V0006 | G04 | Observations acide-base pendant la transition et au début de la vie postnatale | Références capillaires repérées chez des nouveau-nés à terme ; dynamique des contributions respiratoire et rénale, autres âges et vieillissement encore à sourcer. |
| V0007 | G05 | Absorption, réserves et adaptation normale aux apports selon l’âge | Premières sources d’absorption par substrat pour AGE-02 à AGE-05 ; voir l’audit G05 ci-dessous. Réserves, flux portaux, transport lymphatique et vieillissement encore à sourcer. |

**Règle de contrôle :** une source est d’abord « repérée pour une observable » ; elle ne devient exploitable qu’après contrôle du protocole, de la population, des variables, des unités, des droits et de l’incertitude. Une calibration exige un jeu défini ; une vérification indépendante exige d’autres données ou conditions non utilisées pour le réglage. Toute case non documentée reste inconnue, pas constante. Pour V0001–V0007 : références candidates pour chaque fiche, **0 profil complet validé**. Les autres groupes restent à inventorier ; ces chiffres ne changent pas les comptes anatomiques C/K ni les critères V1.

## Preuves candidates pour les boucles vestibulaires

| ID | Périmètre | Références et limites |
|---|---|---|
| V0008 | G13 / K0102 : réponse oculaire compensatrice à un mouvement de tête | [Pogson et coll.](https://pubmed.ncbi.nlm.nih.gov/31042447/), 80 participants de 16 à 84 ans, mesure monoculaire : ne pas poser un gain identique pour tous les plans. [Étude pédiatrique, PMID 28936193](https://pubmed.ncbi.nlm.nih.gov/28936193/) : référence distincte pour l’enfant, avec un autre dispositif. Ne pas fusionner les courbes sans comparer méthodes et populations ; rien de conclu pour la période prénatale ou la transition néonatale. |
| V0009 | G12 / G13 / L05 / K0103 : activité sympathique séparée de la pression et du mouvement oculaire | [Étude humaine, PMID 14715492](https://pubmed.ncbi.nlm.nih.gov/14715492/) : huit sujets, hausse de l’activité sympathique musculaire dans les conditions étudiées, sans hausse détectée de pression moyenne. [Étude combinant deux stimulations, PMID 11133916](https://pubmed.ncbi.nlm.nih.gov/11133916/) : ne pas généraliser l’effet à tous les stimuli ni l’extrapoler à tous les âges. |
 
Ces preuves candidates ne qualifient aucun profil d’âge en entier et ne constituent pas une indication clinique.

## Audit de preuve : filtration, concentration urinaire et acidité à la naissance

| ID | Profils et observation couverts par la source | Ce que la source ne démontre pas |
|---|---|---|
| V0005 | **AGE-01/02**, filtrations mesurées : [analyse de données individuelles et agrégées chez des enfants nés à terme](https://pubmed.ncbi.nlm.nih.gov/35474022/), 881 participants, 978 valeurs ; changement rapide les premiers jours puis progression plus graduelle jusqu’à quatre semaines. [Cohorte mesurée par clairance de l’inuline](https://pubmed.ncbi.nlm.nih.gov/940703/), 38 nouveau-nés de 25 à 42 semaines gestationnelles, observés entre deux jours et neuf semaines. | Garder les mesures absolues et indexées à la surface corporelle distinctes ; ne pas assimiler clairance mesurée et estimation par créatinine. La cohorte de gestations mixtes n’est pas une validation du profil prématuré, et V0004 ne comble pas l’intervalle entre enfance et âge adulte. Vérifier la réutilisation éventuelle de la cohorte historique dans l’analyse agrégée avant de la traiter comme confirmation indépendante. |
| V0006 | **AGE-01**, [mesures capillaires autour de la naissance après césarienne, transition sans aide médicale](https://pubmed.ncbi.nlm.nih.gov/35549676/), 132 nouveau-nés à terme ; **AGE-02**, [mesures capillaires autour de 48 heures](https://pubmed.ncbi.nlm.nih.gov/16109393/), 126 nouveau-nés à terme. | Deux cohortes séparées, pas une trajectoire individuelle. Ne pas traiter des mesures capillaires comme artérielles, ni utiliser une valeur basale pour ajuster un délai de compensation ou isoler la contribution rénale. Pas de preuve pour les autres âges. |
| V0010 | **AGE-04**, exemple de [mesure populationnelle de l’osmolalité urinaire du matin](https://pubmed.ncbi.nlm.nih.gov/8971881/) ; la source sépare des enfants avec et sans énurésie. | L’échantillon du matin ne mesure pas la capacité maximale et ne fournit pas la courbe de maturation chez le nouveau-né. Garder horaire, hydratation et conditions du recueil. Les profils AGE-01 à AGE-03 restent sans preuve retenue pour cette variable. |

### Vérifications exigées avant tout usage de ces références

- Réserver à chaque observation son domaine : âge, terme, méthode, unité, compartiment et type de statistique. Un intervalle de confiance autour d’une moyenne estimée n’est pas une plage de normalité individuelle.
- Vérifier séparément le filtrat (G03), la concentration urinaire (G03) et le bilan acide-base (G04). Un accord sur une seule grandeur ne ferme pas la boucle ni le profil.
- Garder au moins une source indépendante de l’ajustement pour chaque comparaison. Publier les écarts et signaler les profils sans preuve plutôt que prolonger une courbe d’un autre âge.

Ce relevé nouveau ne change aucun seuil clinique, registre d’implémentation ou état de validation.

## Audit de preuve G05 : distinguer absorption, transport et rétention

| Profil et variable | Étude humaine primaire | Interprétation et limite |
|---|---|---|
| AGE-02/03 : lipides dans les premières semaines et les premiers mois | [Rings et coll., mesures répétées par traceurs et bilans fécaux, PMID 11756640](https://pubmed.ncbi.nlm.nih.gov/11756640/) : huit enfants nés à terme et seize prématurés. Les indicateurs ne sont pas les mêmes chez les enfants nourris au lait maternel et chez ceux recevant une préparation. | Séparer hydrolyse du substrat, apparition du marqueur dans le sang et bilan fécal. Le résultat circulant ne donne pas les débits porte et lymphatique. Ne pas traiter les deux populations gestationnelles comme une série unique ni présenter le petit sous-groupe à terme comme une courbe normative. |
| AGE-03 : effet de la composition de l’apport | [Essai croisé chez des nourrissons nés à terme, PMID 28410612](https://pubmed.ncbi.nlm.nih.gov/28410612/) : 33 nourrissons, dont 17 garçons pour la phase de bilan métabolique. | Le contraste porte sur deux préparations étudiées ; il ne mesure ni l’effet de l’âge seul, ni l’écart entre allaitement et préparation. Conserver séparément le bilan lipidique et la rétention du calcium. |
| AGE-04/05 : absorption du calcium et maturation | [Abrams et Stuff, mesure à double traceur, PMID 7942582](https://pubmed.ncbi.nlm.nih.gov/7942582/) : 51 filles de 4,9 à 16,7 ans, comparées selon la phase pubertaire. [Suivi longitudinal, PMID 10843156](https://pubmed.ncbi.nlm.nih.gov/10843156/) : mesures répétées à partir de 7 ou 8 ans. | Distinguer âge, maturation et apport ; ne pas remplacer l’absorption intestinale par la rétention calculée ou le gain osseux. Vérifier les populations et le protocole avant de traiter la seconde étude comme une validation indépendante. Pas d’extrapolation aux garçons ni aux personnes âgées. |

**Reste ouvert :** aucune étude ci-dessus ne mesure le couplage complet entre intestin, circulation porte, foie, lymphe et tissu de stockage. Pour fermer G05, référencer séparément chaque trajet et documenter les preuves manquantes chez l’adulte et au vieillissement. V0007 reste une fiche candidate ; aucun nouveau profil qualifié.

## Preuves candidates tégumentaires : la perte passive n’est pas la sudation

| ID | Observable et profils | Études humaines et limites |
|---|---|---|
| V0011 | G09 / C0206, C0214, C0222 : transport d’eau à travers la barrière épidermique, AGE-02/03 et comparateurs adultes | [Visscher et coll., PMID 10720988](https://pubmed.ncbi.nlm.nih.gov/10720988/) : 31 enfants nés à terme, visites répétées sur 28 jours, sites couverts et découverts. Les mesures sous occlusion ne sont pas un flux à l’air libre ; les sites du nourrisson ne correspondent pas tous à l’avant-bras adulte. [Nikolovski et coll., PMID 18200056](https://pubmed.ncbi.nlm.nih.gov/18200056/) : comparaison nourrissons/adultes incluant des mesures du transport d’eau. Garder séparés site, exposition, hydratation, pH et mesure du flux ; aucune extrapolation prénatale ni au prématuré. |
| V0012 | G09 / C0214, C0222 : état basal et cinétique de récupération de la barrière, AGE-06 et AGE-08 | [Ghadially et coll., PMID 7738193](https://pubmed.ncbi.nlm.nih.gov/7738193/) : comparaison humaine entre 20–30 ans et plus de 80 ans, complétée par un volet murin. Une mesure basale et la récupération après perturbation sont deux observables distinctes. Ne pas utiliser les données animales comme preuve d’un mécanisme humain ni interpoler AGE-07 à partir de ces deux classes. |
| V0013 | G07 / C0220 : sudation active et bilan thermique, AGE-06/07 | [Exposition passive et mesures locales, PMID 17242944](https://pubmed.ncbi.nlm.nih.gov/17242944/) : 45 hommes répartis en trois classes d’âge. [Effort en ambiance chaude et sèche, état hydrique contrôlé, PMID 30480873](https://pubmed.ncbi.nlm.nih.gov/30480873/) : mesures à l’échelle du corps par calorimétrie. Ne pas confondre débit de sueur local, évaporation corporelle effective et variation de température centrale. Il manque des preuves pour l’enfant, les sujets très âgés et les conditions non étudiées. |

**Contrôle demandé avant clôture :** conserver séparément les flux passifs d’eau (G09), la sécrétion active (G07) et la chaleur effectivement transférée. Les coupler au bilan hydrique (G03) une seule fois par trajet ; demander une vérification indépendante des bilans peau–sang–environnement. Pas de coefficient clinique ajouté, aucun profil qualifié pour J0.

## V0014 — Mesures conjointes de la réponse cardio-respiratoire chez l’adulte

**Périmètre :** AGE-06, G01/G02 ; réponse à une variation de disponibilité en oxygène, avec comparaison avant, pendant et après. Il s’agit d’une référence candidate d’expérience physiologique publiée, pas d’un protocole à reproduire chez des personnes.

| Rôle proposé | Étude humaine primaire | Portée pour la carte |
|---|---|---|
| Comparaison cardio-respiratoire principale à instruire | [PMID 34047414](https://pubmed.ncbi.nlm.nih.gov/34047414/) : pendant et après deux profils d’hypoxie intermittente à CO₂ contrôlé, même étude chez 14 adultes sains, dont quatre femmes. Elle a mesuré fréquence respiratoire, volume courant, ventilation minute, fréquence cardiaque et pression artérielle moyenne. | Vérifier les valeurs temporelles et la synchronisation effectivement accessibles, le référentiel temporel et le témoin. Les deux profils sur la même cohorte ne constituent pas deux validations indépendantes. La pression et la fréquence cardiaque ne suffisent pas à établir le débit cardiaque ou la perfusion. |
| Comparaison partielle du volet circulatoire | [PMID 11038407](https://pubmed.ncbi.nlm.nih.gov/11038407/) : débit cardiaque et fréquence suivis lors d’une exposition soutenue, avec et sans bêtablocage. | Ne pas mélanger contrôle et intervention pharmacologique, ni transférer des constantes de réponse d’une exposition de plusieurs heures vers une perturbation brève. |
| Comparaison partielle du volet ventilatoire | [PMID 1615227](https://pubmed.ncbi.nlm.nih.gov/1615227/) : relation entre niveaux d’oxygène de fin d’expiration et ventilation sous contrôle du CO₂. | Une relation ventilatoire isolée ne donne ni débit cardiaque ni trajectoire conjointe. Ne pas traiter la pression de fin d’expiration comme la quantité d’oxygène transportée par le sang. |

**Conditions avant de retenir un jeu de vérification :** obtenir les séries et leurs droits d’usage, marquer les fenêtres et unités, distinguer la consigne externe de l’oxygénation mesurée, identifier les paramètres déjà utilisés par les modèles candidats, et conserver une source ou condition non utilisée pour leur réglage. Documenter séparément les observables sans preuve (dont débit cardiaque simultané), sans reconstituer des séries individuelles à partir de moyennes d’article. Rien ne qualifie encore G01/G02 ni AGE-06.

### Accès aux séries V0014

La [déclaration de disponibilité de Keough et coll.](https://physoc.onlinelibrary.wiley.com/doi/abs/10.1113/EP089443) prévoit un accès sur demande raisonnable d’un chercheur qualifié. Aucun dépôt ouvert ni droit de redistribution vérifié ; aucune demande envoyée. Ne pas traiter une figure de synthèse comme un fichier de séries individuelles.

## V0015 — Contrôle temporel complémentaire : ECG et respiration

[Cardiorespiratory DB, version 1](https://data.mendeley.com/datasets/y7vs4yby9y/1), DOI `10.17632/y7vs4yby9y.1`, déclare **CC BY 4.0 pour les données**. [L’article descriptif](https://pmc.ncbi.nlm.nih.gov/articles/PMC11039937/) possède sa propre licence CC BY-NC 4.0 ; ne pas confondre les deux. La fiche du jeu est vérifiée ; aucun fichier individuel téléchargé, intégré ou redistribué.

- **Candidat AGE-06 / G01–G02** : signaux de respiration et d’ECG chez 50 adultes jeunes en bonne santé, au repos et pendant des changements respiratoires volontaires. Les auteurs décrivent un alignement des deux appareils par corrélation et des événements annotés. Un futur contrôle pourrait vérifier la cohérence temporelle entre signal respiratoire et intervalles cardiaques, pas une causalité déduite d’un décalage entre capteurs.
- **Limite d’usage :** le signal de ceinture ne vaut pas une ventilation minute calibrée ; l’ECG ne mesure ni pression, ni débit sanguin, ni échanges gazeux. Ce jeu ne valide pas un modèle d’hypoxie, de thermorégulation ou de vieillissement, et ne remplace pas V0014.
- **Avant qualification :** vérifier horodatages, unités, fenêtres, précision de synchronisation et versions effectivement distribuées. Réserver des participants non utilisés pour le réglage si cette épreuve est retenue. Attribution et règles de traitement des données à documenter avant réemploi.

## V0016 — G06 : demande à l’effort et récupération

Séparer la charge externe (vitesse et pente du tapis ou puissance mécanique du vélo), la demande métabolique et les réponses mesurées (ventilation, consommation d’oxygène et fréquence cardiaque). Ces observables ne mesurent ni l’activation individuelle des muscles, ni le retour sensoriel, ni le débit cardiaque.

| Périmètre | Source primaire candidate | Frontière de vérification |
|---|---|---|
| AGE-04 et AGE-06 : transition après effort bref sur vélo | [Étude enfant/adulte, PMID 1757338](https://pubmed.ncbi.nlm.nih.gov/1757338/) : montée et récupération de la consommation d’oxygène sur plusieurs charges relatives. | Garder le protocole et la plage d’âge propres à l’étude ; n’en déduire ni une courbe d’âge continue ni une mesure conjointe de fréquence cardiaque si elle n’est pas accessible. |
| AGE-06 et AGE-07 : montée et récupération de la fréquence et de la consommation d’oxygène | [Simões et coll., PMID 23117650](https://pubmed.ncbi.nlm.nih.gov/23117650/) : 14 hommes jeunes et 14 hommes âgés en bonne santé, vélo, intensités définies par le protocole. | Comparaison de deux groupes, pas une trajectoire de vieillissement individuel. Ne pas extrapoler aux femmes, aux très âgés ou à une récupération après un autre type d’effort. |
| Série temporelle complémentaire pour l’adulte à caractériser | [PhysioNet, Malaga v1.0.1](https://physionet.org/content/treadmill-exercise-cardioresp/1.0.1/) : 992 épreuves sur tapis, mesures respiratoires souffle par souffle et fréquence cardiaque. Licence déclarée : PhysioNet Contributor Review Health Data License 1.5.0, à examiner avant usage. | **992 épreuves, pas 992 personnes.** Si un jeu est constitué, séparer par participant et non par épreuve, distinguer les protocoles par paliers et par rampe, et analyser le retour à la marche comme récupération active, non comme retour au repos. Cohorte de sportifs : pas de norme universelle. |

La fiche ne ferme pas la boucle G06 : documenter ensuite commande, retour sensoriel, charge musculaire et contribution circulatoire par des sources adaptées. Aucun fichier individuel téléchargé, aucune comparaison de modèle lancée et aucun profil qualifié.

## V0017 — Marche saine : distinguer variation d’âge, vitesse et environnement

Périmètre G06 et K0104/K0109 : le mouvement articulaire et la réaction du sol peuvent être comparés, mais ils ne mesurent pas la force d’un tendon ni la commande nerveuse. K0105 et K0110 restent des preuves distinctes de retour sensoriel.

| Périmètre | Référence primaire | Utilisation candidate et limites |
|---|---|---|
| AGE-06 et AGE-07 : marche adulte, au sol et sur tapis | [Fukuchi et coll., PeerJ e4640](https://peerj.com/articles/4640/) ; [jeu figshare v4, CC BY 4.0](https://figshare.com/articles/dataset/A_public_data_set_of_overground_and_treadmill_walking_kinematics_and_kinetics_of_healthy_individuals/5722711/4) : 42 volontaires sains, 24 jeunes et 18 âgés ; cinématique du bassin et du membre inférieur, plateformes de force ou tapis instrumenté. | Comparer d’abord des vitesses et des environnements compatibles. Ne pas traiter les mesures répétées comme de nouveaux participants et ne pas fusionner tapis et sol. La cinétique articulaire calculée dépend de la convention et de la méthode ; seuls les signaux instruments sont mesurés directement. |
| AGE-04 et AGE-05 : effet de la vitesse chez l’enfant et l’adolescent | [Schwartz et coll., PMID 18466909](https://pubmed.ncbi.nlm.nih.gov/18466909/), 83 enfants de 4 à 17 ans au développement typique. Étude de la cinématique, de la cinétique, de l’EMG de surface et des paramètres spatio-temporels à plusieurs vitesses. | Référence pédiatrique candidate ; l’article ne suffit pas à isoler l’âge de la taille et de la maturation, ni à confirmer le droit de réutiliser toutes les séries. Pas de transposition aux premiers pas ni de réduction homothétique d’une marche adulte. |

**Comparaison à concevoir avant tout code :** distinguer vitesse absolue et vitesse rapportée à la morphologie ; séparer phase d’appui et d’oscillation, mesures en temps réel et courbes normalisées sur un cycle. Préserver une comparaison indépendante par participant et par étude si le protocole le permet. Les données brutes n’ont pas été téléchargées ni importées. Aucun profil et aucun couplage ne sont qualifiés.

**Contrôles pédiatriques complémentaires.** [PhysioNet Gait Maturation v1.0.0](https://physionet.org/content/gait-maturation-db/1.0.0/) (ODC Attribution 1.0) fournit la durée de foulée, de contact du talon au contact suivant du même pied, en secondes. L’[inventaire des fichiers](https://physionet.org/content/gait-maturation-db/1.0.0/data/) donne 50 enfants, mais **trois seulement entre 120 et 131 mois**. Contrôle candidat de chronométrie et de variabilité, avec l’enfant comme unité indépendante, pas chaque foulée ; ce n’est ni une norme à 10 ans, ni un jeu d’angles, de forces ou de commande. Choisir à l’avance une bande d’âge et de vitesse, sans redimensionner une courbe d’adulte.

[Senden et coll., Data in Brief 109142](https://doi.org/10.1016/j.dib.2023.109142) publient des courbes et tableaux séparés pour les 9–10 ans, avec trois vitesses sur tapis instrumenté en réalité virtuelle. Comparer les angles ou le temps de foulée par vitesse et dans ce protocole, pas comme une marche au sol. Le [dépôt OSF](https://doi.org/10.17605/OSF.IO/3XQEW) est référencé sans importer ses fichiers, dont les droits de réutilisation individuels restent à vérifier. Garder les séries PhysioNet, Senden et Schwartz distinctes ; aucune validation d’âge nouvelle.

## V0018 — Marche et respiration simultanées : référence ouverte et contrôle du débit séparé

**Périmètre candidat :** G01/G02/G06 et L02. La preuve recherchée porte sur des variables réellement observées ensemble, non sur la juxtaposition de courbes issues de personnes ou de protocoles différents.

- **Source ouverte :** [Molina Arias et coll., AGH Kraków, V1](https://agh.rodbuk.pl/dataset.xhtml?persistentId=doi%3A10.58032%2FAGH%2FD5WLM0), DOI `10.58032/AGH/D5WLM0`, **CC BY 4.0** porté par le dépôt. Quatorze adultes, repos puis marche sur tapis avec respiration spontanée ou guidée. Signaux du membre inférieur et de respiration thoracique distincts, auxquels s’ajoutent ventilation minute, volume courant, fréquence respiratoire, consommation d’oxygène, quotient d’échange respiratoire et fréquence cardiaque souffle par souffle. La production de CO₂ peut être dérivée du quotient et de la consommation d’O₂ ; la conserver étiquetée comme dérivée si utilisée.
- **Temps et contrôle :** la fiche du dépôt décrit `trials.csv` (association des fichiers et alignement des horloges) et `data_dictionary.csv` (variables). Les fichiers n’ont pas été examinés : vérifier les colonnes, leurs unités, les décalages et l’origine temporelle ; vérifier un essai spontané et sa référence de repos séparément. Distinguer consigne sonore et cadence respiratoire effectivement observée, puis séparer les participants de réglage et de contrôle.
- **Mesure distincte du débit sanguin :** [Cummin et coll., PMID 3083100](https://pubmed.ncbi.nlm.nih.gov/3083100/) : trois sujets ont répété des transitions repos–vélo ; ventilation souffle par souffle et débit cardiaque Doppler battement par battement. Les premiers instants sont présentés sous forme de moyennes par fenêtres de quatre secondes. Candidat pour une vérification agrégée à l’entrée dans l’effort, sans séries individuelles ouvertes établies ni preuve de récupération. Ne pas l’aligner sur Kraków comme s’il s’agissait d’un même essai.

Kraków n’observe pas le débit cardiaque. La fréquence seule ne le remplace pas ; les comparaisons de marche ne remplacent ni V0014 en hypoxie ni V0017 pour les forces au sol. Aucune mesure importée, aucun calcul de modèle exécuté, aucun âge ni couplage qualifié.

### V0024 — Transition cardio-respiratoire à terme, premières minutes (AGE-01 / G01–G02)

- [Padilla-Sánchez et al., J Pediatr 2020, PMID 32710909](https://pubmed.ncbi.nlm.nih.gov/32710909/) : 282 nouveau-nés à terme, respiration spontanée, naissance par voie basse et clampage à au moins 60 secondes. SpO₂ préductale et fréquence issue du même oxymètre, mesures toutes les deux secondes pendant les dix premières minutes. Les courbes publiées décrivent la distribution des observations ; le groupe avec clampage immédiat de la comparaison est historique, pas un bras concurrent.
- [Bjorland et al., Arch Dis Child Fetal Neonatal Ed, PMID 33172876](https://pubmed.ncbi.nlm.nih.gov/33172876/) : 898 nouveau-nés à terme, voie basse et clampage différé ; fréquence cardiaque par ECG à une seconde d’intervalle, de 5 secondes à 5 minutes après naissance. Cette cohorte indépendante du premier article renseigne la fréquence cardiaque dans son propre protocole, pas la SpO₂.

**Contrôle proposé, non qualifié** : vérifier séparément que la simulation peut représenter les deux observables du premier protocole et comparer sa fréquence cardiaque au second, en tenant compte du temps depuis la naissance et de la méthode de mesure. Ne pas fusionner les courbes, supposer que le pouls de l’oxymètre est une trace ECG, ni déduire une relation individuelle des percentiles agrégés. Aucune de ces références ne fournit une mesure simultanée de ventilation ou de débit cardiaque, ni une preuve de fermeture du canal à ajouter à V0001. Elles ne couvrent ni la césarienne ni la prématurité pour ce contrôle. Accès aux séries individuelles et droits non vérifiés ; aucune donnée importée. Pas de validation du profil AGE-01 ni de règle clinique issue de ce relevé.

### V0027 — Canal artériel : flux bidirectionnel et fermeture fonctionnelle (AGE-01 / G01–G15 / L06)

**Preuve candidate**, liée à K0065 et C0260 dans la [cartographie](P01_CARTOGRAPHIE_ORGANISME.md). C0261 reste un repère ligamentaire, pas une voie de flux. Cette fiche complète V0001 (fermeture chez les nouveau-nés à terme) et V0024 (saturation préductale et fréquence) sans en déduire une trajectoire commune.

| Source primaire | Observations documentées | Limite de réutilisation |
|---|---|---|
| [PMID 24966129, flux mesuré peu après la naissance](https://pubmed.ncbi.nlm.nih.gov/24966129/) | 24 nouveau-nés en bonne santé, nés à terme par césarienne programmée ; mesures échographiques à 2, 5 et 10 min, fréquence par ECG. Diamètre et flux dans les deux sens sont rapportés séparément ; le rapport médian des flux artère pulmonaire → aorte / aorte → artère pulmonaire diminue entre 2 et 10 min. | Ce rapport résume une cohorte ; il n’impose ni inversion à une minute fixe pour chaque enfant, ni fermeture lorsque les deux flux s’équilibrent. Aucune extrapolation à la voie basse, à la prématurité ou au reste de la journée. |
| [Shiraishi et Yanagisawa, PMID 1946007](https://pubmed.ncbi.nlm.nih.gov/1946007/) | 25 nouveau-nés à terme examinés par Doppler couleur à partir de 2 à 7 h. Au premier examen 19 présentent un passage dans les deux sens et six un passage continu aorte → artère pulmonaire. La fermeture fonctionnelle est définie par l’absence de flux détecté. | Cette cohorte n’est pas le suivi des 24 enfants de l’autre étude. Absence de signal Doppler et fermeture anatomique sont deux observations distinctes ; aucun délai anatomique n’en est déduit. |

**Contrôle proposé** : conserver deux flux directionnels et leur bilan signé (même unité et fenêtre), le diamètre et la détectabilité comme observables distinctes. Un bilan voisin de zéro ne suffit pas à conclure à l’absence de passage. Comparer les temps d’observation avec leurs protocoles respectifs ; ne pas interpoler entre 10 min et 2 h en raccordant des enfants différents, ni importer la saturation des cohortes V0024 dans cette comparaison. Données individuelles et droits non vérifiés ; aucune demande ni importation. Profil AGE-01 non qualifié.
