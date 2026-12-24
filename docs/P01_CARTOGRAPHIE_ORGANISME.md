# P01 — Cartographie de l’organisme et ordre de développement

Statut : **J0 en cours, carte de haut niveau à relire**. Les lignes ci-dessous sont une décomposition d’ingénierie, pas un inventaire terme à terme achevé, une liste de capacités implémentées ni un modèle clinique. Le P01 technique et ses compteurs restent distincts de ce programme de recherche.

La [matrice de périmètre J0](P01_MATRICE_PERIMETRE_J0.md) relie les 16 chapitres TA2 et détaille les contrôles nécessaires avant de déclarer l’inventaire achevé.

## 1. Deux cartes, reliées par des identifiants

- **Anatomie et histologie : de quoi l’organisme est-il fait ?** Une structure possède un identifiant stable, une référence externe, un niveau (système, organe, partie, compartiment, tissu ou état transitoire), une localisation et, le cas échéant, une latéralité. Les synonymes sont des alias ; les relations « partie de », « contient » et « tapissé par » ne se confondent pas.
- **Physiologie : qu’est-ce qui agit sur quoi ?** Un groupement fonctionnel relie deux, trois ou davantage de participants. Un participant peut être partagé par plusieurs groupes. Une alliance désigne le couplage explicite de groupements, sans dupliquer l’état d’un organe. Chaque boucle indique le sens des signaux et ce qu’elle échange ; une co-occurrence n’est pas une causalité.
- **Références :** utiliser les [terminologies FIPAT](https://ifaa.net/committees/anatomical-terminology-fipat/fipat-ifaa-terminologies/) pour l’anatomie, l’histologie, la neuroanatomie et l’embryologie ; noter l’édition exacte, la provenance et les droits avant toute intégration de données. Les [groupes d’âge MeSH](https://www.ncbi.nlm.nih.gov/mesh/68009273) servent à indexer les sources, pas à définir des seuils physiologiques universels. [OpenStax](https://openstax.org/books/anatomy-and-physiology-2e/pages/4-chapter-review) sert de contrôle pédagogique des grandes familles tissulaires, pas de jeu de paramètres ou de données redistribuables.

## 2. Inventaire de premier niveau

| ID | Famille | Entités à déplier dans le registre |
|---|---|---|
| A01 | Squelettique | Crâne, colonne, cage thoracique, ceintures et membres ; os, périoste, moelle, cartilage |
| A02 | Articulaire et fascial | Articulations, capsules, synoviale, ligaments, bourses, fascias |
| A03 | Musculaire | Muscles squelettiques par région, diaphragme, tendons ; tissus cardiaque et lisse référencés dans leurs organes |
| A04 | Cardiovasculaire | Cœur et valves, conduction, circulation coronaire et pulmonaire, artères, veines, microcirculation |
| A05 | Sang et hématopoïèse | Plasma, érythrocytes, leucocytes, plaquettes, moelle hématopoïétique, hémostase |
| A06 | Respiratoire | Fosses nasales, voies aériennes, larynx, trachée, bronches, poumons, alvéoles, plèvres |
| A07 | Digestif | Bouche, dents, langue, glandes salivaires, pharynx, œsophage, estomac, intestins et rectum ; foie, voies biliaires, vésicule, pancréas exocrine, péritoine |
| A08 | Urinaire | Reins et néphrons, uretères, vessie, urètre |
| A09 | Endocrinien | Hypothalamus, hypophyse, pinéale, thyroïde, parathyroïdes, surrénales, pancréas endocrine, gonades et tissus endocrines distribués |
| A10 | Nerveux | Encéphale, moelle, méninges, liquide cérébrospinal, système périphérique et autonome, système entérique |
| A11 | Sensoriel | Vision, audition, équilibre, olfaction, goût, somesthésie et proprioception ; organes, récepteurs et voies |
| A12 | Lymphatique et immunitaire | Lymphe, vaisseaux et ganglions, thymus, rate, tissus lymphoïdes, cellules résidentes et circulantes |
| A13 | Tégumentaire | Épiderme, derme, tissu sous-cutané, poils, ongles, glandes et barrières |
| A14 | Reproducteur | Gonades, conduits, voies génitales, glandes annexes, utérus, appareil mammaire et cycles reproductifs |
| A15 | Développement et compartiments transitoires | Annexes fœtales, placenta et interface materno-fœtale, changements à la naissance ; frontières explicites entre organismes |
| A16 | Compartiments transversaux | Liquides intra- et extracellulaires, plasma et interstitium, matrices, cavités et membranes ; chaque stock a un propriétaire |

**Tissus :** T01 épithélial (revêtement, glandulaire, endothélium, mésothélium ; spécialisation locale) ; T02 conjonctif (lâche/dense, adipeux, cartilage, os, sang, matrice) ; T03 musculaire (squelettique, cardiaque, lisse) ; T04 nerveux (neurones, glies et organisation locale). Les barrières, vaisseaux et interfaces composites croisent ces familles. Le niveau cellulaire, les microbiotes en interface et les variations anatomiques sont inventoriés à part, avec leur niveau de détail et leurs limites.

## 3. Groupements fonctionnels à développer

| ID | Couplage (IDs d’anatomie) | Variables échangées et première preuve attendue |
|---|---|---|
| G01 | Cœur + poumons + sang (A04–A06) | Débit, pressions, échanges gazeux ; comparer la réponse à une perturbation d’entrée à une référence indépendante, sans imposer la sortie |
| G02 | Commande ventilatoire + muscles + G01 (A03, A06, A10) | Signal respiratoire, mécanique ventilatoire et gaz ; vérifier la réponse et la récupération après perturbation, avec contrôle sans boucle |
| G03 | Rein + circulation + hormones (A04, A08, A09, A16) | Débits, eau, sels et signaux ; vérifier bilans, temps de réponse et compensation après variation d’apport |
| G04 | Poumon + rein + sang (G01, G03, A05) | CO₂, acidité, tampon et compensation ; vérifier les contributions distinctes et l’absence de double comptage |
| G05 | Intestin + foie + pancréas + tissus de stockage (A07, A09, A03, T02) | Absorption, flux de substrats, stocks et signaux ; vérifier le passage entre deux états d’apport physiologiques |
| G06 | Muscles + squelette + nerfs + G01 (A01–A03, A10–A11) | Charge, commande, retour sensoriel et demande métabolique ; vérifier effort puis récupération sans trajectoire prescrite |
| G07 | Peau + circulation + muscles + commande centrale (A13, A04, A03, A10) | Chaleur, pertes hydriques et commande ; vérifier le bilan thermique et la réponse à une variation ambiante bornée |
| G08 | Capillaires + interstitium + lymphatiques + rein (A04, A12, A16, A08) | Pressions, flux et volumes ; confronter la redistribution et le retour à l’équilibre |
| G09 | Barrières épithéliales + interstitium + réparation tissulaire (A07, A12–A13, A16) | Échanges locaux, intégrité et renouvellement ; vérifier une réparation ou un renouvellement non infectieux borné sans uniformiser les tissus |
| G10 | Moelle + sang + paroi vasculaire (A01, A04–A05) | Production, transport et renouvellement ; séparer les stocks et vérifier le bilan de renouvellement |
| G11 | Os + rein + intestin + endocrinien (A01, A07–A09) | Flux minéraux, stocks et signaux ; vérifier bilan et régulation lors d’une variation d’apport bornée |
| G12 | Cerveau + autonome + endocrinien + organes cibles (A10, A09, A04, A06–A08) | Signaux, délais et rétroactions ; vérifier une modulation mesurable en maintenant les stocks cohérents |
| G13 | Sens + cerveau + appareil moteur (A11, A10, A01–A03) | Information sensorielle, commande et retour ; vérifier une boucle motrice avec retour absent puis présent |
| G14 | Reproduction + endocrinien + appareil vasculaire (A14, A09, A04) | États et transitions, flux et signaux ; confronter un protocole physiologique défini à une référence indépendante |
| G15 | Mère + placenta + fœtus + transition néonatale (A15, G01, G03, G14) | Transferts entre compartiments distincts et changement de topologie ; séparer les modèles et vérifier les transitions avant toute extrapolation |
| G16 | Foie + rein + transport sanguin (A07–A08, A04–A05) | Distribution et élimination d’un traceur inerte ; vérifier conservation, bilans et temps caractéristiques |

**Alliances à suivre dans le graphe :** L01 équilibre des gaz et du pH (G01–G04) ; L02 effort, énergie et chaleur (G01–G02, G05–G07) ; L03 volume, circulation et drainage (G01, G03, G08) ; L04 transport et échanges tissus-organes (G01, G08–G11, G16) ; L05 perception et régulation (G02, G07, G12–G13) ; L06 développement et transition à la naissance (G01–G04, G14–G15). Pas d’énumération de toutes les combinaisons mathématiques : accepter une alliance seulement si elle décrit un échange réel vérifiable au niveau retenu.

## 4. Fiches obligatoires et ordre d’exécution

Une fiche de groupe renseigne : participants et propriétaire de chaque état ; entrées, sorties, unités et conventions ; ports, sens, délais, pas et résolution ; conditions initiales et enveloppes d’usage ; invariants, observables et référence indépendante ; profils valides et refusés ; tests isolés, intégrés et tests de sensibilité ; statut et lien vers la preuve exacte. Documentation, implémentation et qualification restent trois états distincts.

1. **J0 : clôturer le registre de référence.** Construire un registre versionné des termes dans le périmètre et une matrice de concordance. Chaque entrée est reliée, représentée à une résolution annoncée, explicitement reportée, hors profil ou non documentée. Vérifier par outil les références pendantes, les alias dupliqués, la couverture par famille, les états propriétaires et les entrées sans décision. Soumettre la liste d’écarts et le graphe à revue. Cette première carte ne clôt pas J0.
2. **J1 : organisme sain adulte borné.** Démarrer par G01, puis G02. L’API accepte un état d’entrée, calcule contrôle et perturbations sans imposer les courbes et refuse un profil ou mécanisme non couvert. Mesures et tolérances sont fixées avant comparaison ; vérifier la conservation et le retour vers l’équilibre lorsque le modèle le prévoit.
3. **J2 : variabilité physiologique, groupe par groupe.** Construire des profils distincts et documentés : nouveau-né, nourrisson, enfant, adolescent, adulte, adulte âgé, très âgé ; conserver l’âge numérique et les variables pertinentes pour le groupe, pas un simple multiplicateur. Distinguer différences d’âge entre sujets et évolution d’un sujet au fil du temps. Pas d’interpolation ou d’extrapolation sans preuve. Les branches prénatales et périnatales sont explicites, pas assimilées à un adulte.
4. **J3 : extension par alliances.** Après G01/G02, G03 puis G04 pour l’équilibre des gaz, du volume et du pH ; puis G08/G10/G16 et les autres groupes selon leurs dépendances vérifiées. Avant d’ajouter une alliance, démontrer qu’elle améliore une preuve intégrée sans casser les invariants des groupes.
5. **J4 : perturbations pathologiques bornées après la référence saine pertinente.** Une perturbation agit sur un mécanisme identifié et documenté, pas sur une trajectoire préécrite ; paramètres, mécanismes absents et refus explicites. Les travaux de recherche prédictive suivent le jalon de la feuille de route : prédiction consignée avant une observation indépendante, sans recalage a posteriori.

**Pilotage :** à chaque bilan donner les numérateurs et dénominateurs séparés du registre anatomique, des groupes, des alliances et des profils qualifiés, avec la révision exacte. Ne pas additionner ces compteurs entre eux ni les confondre avec les critères de la V1. Pour J0, publier le dénominateur seulement après verrouillage de l’édition et du périmètre des référentiels.


## 5. Première tranche du registre : circulation et respiration

[Registre numéroté C0001–C0070](P01_REGISTRE_J0_CARDIORESPIRATOIRE.tsv), version J0.1 : **70 entrées annotées**, dont 25 candidates à une représentation initiale distincte, 26 candidates à une représentation agrégée, 19 reportées pour cette tranche. Les 70 sont **non évaluées** pour leur implémentation et leur fonctionnement : les choix de représentation ne sont pas des preuves, et 70 n’est pas le dénominateur anatomique final.

- `id` est indépendant de la ligne, de la version et du classement. Ne jamais le renuméroter ou le réutiliser ; subdivision, renommage ou retrait documentés avec un renvoi.
- `repere_dans` donne un repère de lecture local et ne prétend pas formaliser une inclusion anatomique stricte. Un tiret signifie « pas de parent représenté dans cette tranche », pas « aucun parent dans l’organisme ».
- `grain` et les libellés français sont des annotations originales du projet. `TA06` et `TA12` renvoient à [TA2, chapitres 6 et 12](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Front-Matter.pdf#page=4), identifiés au niveau chapitre ; les numéros FIPAT terme à terme ne sont pas encore associés. `OS18`, `OS20` et `OS22.x` renvoient aux chapitres 18, 20 et sections du [chapitre respiratoire d’Anatomy and Physiology 2e](https://openstax.org/books/anatomy-and-physiology-2e/pages/22-introduction). Ni la nomenclature ni ses tableaux ne sont redistribués.
- `initial` = candidat à un état ou une interface distincte ; `aggregate` = candidat à un état partagé ou simplifié ; `deferred` = présent sur la carte mais hors première représentation. L’état logiciel est indépendant du choix. Plus tard, une preuve pourra pointer vers une révision, un test, un scénario et un résultat : aucun mécanisme de consultation n’est implémenté ici.

### Liens fonctionnels de la tranche

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0001 | Retour systémique C0027/C0028 → C0002 → C0006 → C0003 | G01 | Flux net dans le sens des valves ; définir les limites du volume agrégé, sans deux propriétaires |
| K0002 | C0003 → C0007 → C0020 → C0021/C0022 → C0023 | G01 | Le flux sanguin pulmonaire est distinct du débit d’air |
| K0003 | C0033/C0034/C0035 → voies distales C0042–C0044 → C0045 | G01 | Séparer air alvéolaire et espace mort C0065 ; sens alternatif du débit ventilatoire |
| K0004 | O₂ C0045 → C0049 → C0023 ; CO₂ en sens inverse selon gradients | G01 | Consigner unités et signe ; comparer à un bilan de référence, sans imposer l’issue |
| K0005 | Transport d’O₂ dans C0054 et C0055/C0056 | G01 | Ne pas confondre quantité dissoute, quantité liée et saturation |
| K0006 | C0023 → C0024/C0025 → C0004 → C0008 → C0005 | G01 | Conserver le débit sur un cycle en régime stationnaire et comptabiliser le stockage transitoire |
| K0007 | C0005 → C0009 → C0026 → C0029 ; échange C0029 ↔ C0066 | G01 | Séparer les apports circulants et l’utilisation tissulaire, comptabiliser le retour |
| K0008 | Signaux C0067/C0068/C0069 → commande C0062/C0063 | G02 | Définir modalités et délais distincts ; comparer à une commande non ajustée |
| K0009 | C0062/C0063 → C0064 → C0059 ; actuation mécanique vers C0046–C0048 et volume C0045 | G02 | Contrôler signe, unité et continuité de la pression et du volume ; le bras intercostal C0060 n’emprunte pas C0064 |
| K0010 | Fermeture de boucle : ventilation C0045 et perfusion C0023 → gaz sanguins → signal K0008 | G01/G02 | Deux contrôles : sans perturbation et sans rétroaction ; relever réponse et retour sans imposer la trajectoire |

**Revue J0.1 :** les 70 identifiants sont uniques et consécutifs ; toutes les références métier du tableau ci-dessus sont internes à la tranche. Cela ne constitue pas une revue physiologique indépendante ni une qualification. Prochain ajout du registre : identifiants externes un à un, distinction anatomie/état/compartiment et effets de granularité ; élargir ensuite aux regroupements rein–circulation et poumon–rein–sang. Pour J0, aucun nouveau code, même pour la validation ou la consultation ; les contrôles présentés ici portent sur des documents.


## 6. Deuxième tranche : rein, eau, sels et pH

[Registre numéroté C0071–C0123](P01_REGISTRE_J0_REIN_VOLUME_PH.tsv) : **53 entrées supplémentaires**, dont 23 candidates à une représentation distincte, 19 à un regroupement, 11 reportées. Avec la première tranche : **123 entrées inventoriées** (48 distinctes, 45 agrégées, 30 reportées). Les 123 restent **non évaluées dans le logiciel**. Le dénominateur anatomique final reste indéterminé.

`TA08:n` renvoie à un identifiant ponctuel de [TA2 2.07, partie III, chapitre 8](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-3.pdf#page=22). Les 16 lignes portant cette annotation pointent vers 14 identifiants externes : l’identifiant générique du rein est partagé par deux fiches latéralisées propres à SimuMonde. La fiche générique n’ajoute pas un troisième rein ni un stock. Ce sont des renvois, pas une reproduction d’une nomenclature. Les autres entrées se réfèrent à l’[anatomie microscopique rénale (25.4)](https://openstax.org/books/anatomy-and-physiology-2e/pages/25-4-microscopic-anatomy-of-the-kidney), à la [régulation rénale (25.8)](https://openstax.org/books/anatomy-and-physiology-2e/pages/25-8-endocrine-regulation-of-kidney-function) et à l’[équilibre acido-basique (26.4)](https://openstax.org/books/anatomy-and-physiology-2e/pages/26-4-acid-base-balance), ou aux sections correspondantes du même ouvrage. Le groupe G03 renvoie également aux frontières d’apport et de pertes extrarénales qu’il reste à détailler.

### Liens fonctionnels supplémentaires

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0011 | C0026 → C0104 → C0105 → C0089 → C0106 → C0107/C0108 → C0109 → C0028 | G03 / L03 | Définir les bifurcations ; ne pas assimiler débit de perfusion et débit de filtration |
| K0012 | Filtration de C0089 vers l’espace capsulaire C0441 via C0092 (capsule C0090 comme repère anatomique) | G03 | Tenir le bilan eau et solutés filtrés ; vérifier séparément que la cellule sanguine C0055 ne suit pas le filtrat dans le scénario de référence |
| K0013 | Filtrat de C0441 → C0093 → C0094 → C0097 → C0098 → C0120 | G03 / G04 | Séparer flux tubulaire interne et sortie ; pas de double débit en comptant l’anse et ses branches |
| K0014 | Eau et solutés : échanges entre C0093/C0094/C0097/C0098 et voisinage C0107/C0108 | G03 | Donner un signe par soluté et un bilan segmentaire ; distinguer réabsorption et sécrétion |
| K0015 | Information tubulaire C0102 → C0101 → modulation locale de C0105 | G03 | Distinguer détection de charge tubulaire, retour vasculaire local et signal hormonal systémique ; comparer avec retour désactivé |
| K0016 | C0113 → chaîne intermédiaire à détailler → C0114 → C0110 → C0111 → transport distal C0097/C0098 | G03 | Séparer signal hormonal et flux de sodium ; activation intermédiaire non traitée comme conversion directe de la rénine en angiotensine |
| K0017 | C0112 → perméabilité à l’eau de C0098 → bilan C0120 et C0116 | G03 | Vérifier le sens sur une variation physiologique bornée ; ne pas attribuer automatiquement le même effet à la sortie de sel |
| K0018 | C0054 ↔ C0116 ↔ C0117 via interfaces de compartiments | G03 / L03 | Déduire les concentrations des quantités et volumes au même instant ; pas d’addition du plasma à un total extracellulaire qui le contient déjà |
| K0019 | C0119 ↔ système tampon de C0054/C0118 ; rejet ventilatoire via C0049 et C0045 | G04 / L01 | Séparer pression partielle, quantité dissoute et bicarbonate ; traiter le pH comme observable, pas comme stock |
| K0020 | Conservation du bicarbonate filtré et bilan rénal C0121 + C0122 − C0123 | G04 / L01 | Distinguer conservation et production nette de base ; convention d’unités commune ; ne pas confondre pH urinaire et quantité totale d’acide excrétée |
| K0021 | Couplage C0067–C0069, C0049, C0118 et C0120 | G02/G04 / L01 | Comparer référence, branche respiratoire seule, rénale seule et assemblée ; ne pas figer la durée relative des réponses à toutes les conditions ni compter deux fois une correction |

**Frontières de représentation :** C0120 est un flux à la frontière rénale, pas le stock vésical C0085. Le transport des calices à l’urètre est cartographié, mais le mécanisme de miction et la segmentation anatomique complète restent ouverts. La signification fonctionnelle des horaires selon le profil d’âge et l’attribution des références terme à terme hors sous-ensemble TA08 restent à démontrer. Pas d’interprétation clinique ni de valeurs de réglage.

**Revue textuelle J0.2 :** 123 identifiants C uniques sur les deux registres et 21 identifiants K uniques ; tous les renvois C des deux tables de liens existent. Ces contrôles suivent les documents ; aucun validateur ni code P01 ajouté.

## 7. Troisième tranche : digestion, voies de distribution et réserves

[Registre numéroté C0124–C0157](P01_REGISTRE_J0_DIGESTION_ENERGIE.tsv) : **34 nouvelles fiches** (16 candidates distinctes, 17 agrégées, 1 reportée). Total des trois tranches : **157 fiches** (64 distinctes, 62 agrégées, 31 reportées), toutes non évaluées dans le logiciel. Il ne s’agit pas d’un dénominateur anatomique ni d’un nouveau lot fonctionnel.

TA05:n désigne un identifiant ponctuel de [TA2 2.07, chapitre 5](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-3.pdf). Les repères OS20.5, OS23.6, OS23.7 et OS24.5 renvoient à [la circulation](https://openstax.org/books/anatomy-and-physiology-2e/pages/20-5-circulatory-pathways), [aux organes annexes](https://openstax.org/books/anatomy-and-physiology-2e/pages/23-6-accessory-organs-in-digestion-the-liver-pancreas-and-gallbladder), [à l’absorption](https://openstax.org/books/anatomy-and-physiology-2e/pages/23-7-chemical-digestion-and-absorption-a-closer-look) et [aux états métaboliques](https://openstax.org/books/anatomy-and-physiology-2e/pages/24-5-metabolic-states-of-the-body). Les repères C0153–C0155 sont des stocks, pas des organes ni des nœuds de transport.

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0022 | Apport gastrique C0124 → lumière C0130, segments C0126–C0128 → résidu vers C0129 | G05 | Dissocier contenu et paroi ; ne pas compter C0125 en plus de ses segments. |
| K0023 | C0130 → interface C0134 et entérocytes C0133 → C0135 → C0138 → C0141 | G05 | Contrôler le transfert des substrats hydrosolubles par le circuit porte, avant le retour systémique. |
| K0024 | C0130 → C0133 → C0136 → C0137 → C0157 | G05 / G08 | Suivre le flux des lipides exportés en chylomicrons parallèlement à K0023 ; ne pas imposer cette route à tous les produits lipidiques. |
| K0025 | C0026 → C0140 et C0138 → C0141 ; C0141 → C0142 → C0028 | G05 / G16 | Comptabiliser séparément les deux apports sanguins et l’unique retour hépatique agrégé. |
| K0026 | C0143 → C0144 → C0145 puis C0145 → C0146 → C0130 au duodénum ; branche directe possible C0144 → C0146 | G05 | Distinguer production, stockage et émission ; ne pas rendre le passage vésiculaire obligatoire. |
| K0027 | C0148 → C0149 → C0130 au duodénum | G05 | Séparer flux exocrine dans la lumière et sécrétion endocrine vers le sang. La contribution des cellules canalaires reste à détailler. |
| K0028 | C0150 → C0151/C0152 via sang C0054 ; modulation des flux tissulaires et hépatiques liés à C0153–C0155 | G05 | Distinguer signaux et stocks ; ne pas imposer un effet identique sur chaque tissu. Comparer les tendances physiologiques après et entre apports. |
| K0029 | Stock hépatique C0153 et retour C0142 vers la circulation ; stock musculaire C0154 vers l’usage local | G05 / G06 / L02 | Ne pas assimiler le glycogène musculaire à un stock libérant directement du glucose systémique. |
| K0030 | Eau du contenu colique de C2119 (territoire C2078) → frontière C0156 → compartiment extracellulaire C0116 | G05 / G03 / L03 | Créditer un unique flux au bilan d’eau ; distinguer transit digestif, absorption et sortie. |

**Frontières :** cette tranche est adulte et saine, sans paramètres ni trajectoires fixées. Cavité orale, œsophage, sous-régions coliques, vascularisation détaillée, neurocontrôle entérique, types cellulaires, cycle des sels biliaires, transit plein et références par âge restent ouverts. Le rattachement L02 décrit une dépendance, pas une preuve du couplage exercice–énergie.

## 8. Quatrième tranche : capillaires, interstitium et drainage lymphatique

[Registre numéroté C0158–C0181](P01_REGISTRE_J0_DRAINAGE_LYMPHATIQUE.tsv) : **24 nouvelles fiches** (5 candidates distinctes, 12 agrégées, 7 reportées). Sur quatre tranches : **181 fiches** (69 distinctes, 74 agrégées, 38 reportées). Aucun statut logiciel n’a changé.

Références : [TA2 partie IV, chap. 12–13 et notes 746–747](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=47), [OpenStax 21.1](https://openstax.org/books/anatomy-and-physiology-2e/pages/21-1-anatomy-of-the-lymphatic-and-immune-systems) et [20.3](https://openstax.org/books/anatomy-and-physiology-2e/pages/20-3-capillary-exchange). REF_MICRO est l’[expérience d’Adamson et coll. sur des microvaisseaux non fenestrés de rat](https://pubmed.ncbi.nlm.nih.gov/15073281/), utilisée comme garde-fou conceptuel uniquement, non comme source de paramètres humains. C0137 et C0157 désignent déjà le canal thoracique et sa jonction de retour gauche ; réutiliser ces fiches, plutôt que leur donner de nouveaux IDs.

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0031 | Plasma C0054 ↔ C0158 par l’interface C0159, détail différé C0160 | G08 / L03 | Séparer flux net de liquide et solutés ; ne pas postuler de réabsorption veineuse permanente et universelle. |
| K0032 | C0158 → C0162 → C0161 → C0163/C0164 | G08 | Suivre variation de stock et transfert ; compter une seule fois la capture par le lymphatique. |
| K0033 | Collecteurs C0163/C0164 → C0171 → C0166 → C0172 | G08 / G09 | Identifier afférence et efférence ; pas d’activation immunitaire ni de pertes implicites dans un nœud agrégé. |
| K0034 | C0181 et C0165 modulent l’acheminement du contenu C0180 | G08 | Distinguer propulsion de la paroi et compression extérieure ; les conditions de comparaison devront être spécifiées par territoire. |
| K0035 | C0136 → C0173 → C0137 ; C0174/C0175 → C0137 ; C0176 si présente ; sortie C0157 | G05 / G08 | Raccord détaillé de K0024, pas un second flux digestif. Comparer graphe avec et sans citerne sans changer le bilan total par convention. |
| K0036 | C0178 → C0177 → C0179, ou débouchés directs depuis C0178 selon la configuration | G08 | Ne pas forcer un conduit droit unique ; vérifier l’asymétrie droite/gauche et conserver des frontières de sortie distinctes. |
| K0037 | Retours C0157/C0179 → volume circulant ; C0120 est une sortie indépendante | G03 / G08 / L03 | Les transferts plasma–interstitium–lymphe s’annulent dans leur bilan commun ; ne pas confondre redistribution et perte externe rénale. |

**Frontières :** C0158 est une partie du compartiment extracellulaire C0116, pas un ajout au même total. Aucun répertoire ganglionnaire territorial complet, atlas des microvaisseaux, règle de perméabilité commune aux organes ou paramètre par âge n’est validé ici. Les mécanismes des organes lymphoïdes, la circulation cellulaire et la réparation non infectieuse restent distincts du transport de liquide.

## 9. Cinquième tranche : renouvellement des globules rouges et recyclage du fer

[Registre numéroté C0182–C0204](P01_REGISTRE_J0_RENOUVELLEMENT_SANGUIN.tsv) : **23 nouvelles fiches** (9 candidates distinctes, 8 agrégées, 6 reportées), soit **204 fiches** sur cinq tranches (78 distinctes, 82 agrégées, 44 reportées). Les repères préexistants C0054–C0058 ne sont pas redéfinis.

Sources : [TA2 partie IV, chapitre 13](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=48) et OpenStax 2e, [composition du sang (18.1)](https://openstax.org/books/anatomy-and-physiology-2e/pages/18-1-an-overview-of-blood), [production (18.2)](https://openstax.org/books/anatomy-and-physiology-2e/pages/18-2-production-of-the-formed-elements), [érythrocytes (18.3)](https://openstax.org/books/anatomy-and-physiology-2e/pages/18-3-erythrocytes), [leucocytes et plaquettes (18.4)](https://openstax.org/books/anatomy-and-physiology-2e/pages/18-4-leukocytes-and-platelets) et [absorption (23.7)](https://openstax.org/books/anatomy-and-physiology-2e/pages/23-7-chemical-digestion-and-absorption-a-closer-look).

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0038 | C0183 → C0184/C0185 → sortie C0187 → C0186 → C0055 | G10 | Tenir le bilan de production et le délai de maturation ; rapporter clairement ce qui est compté comme réticulocyte, sans addition au total si celui-ci l’inclut. |
| K0039 | Oxygénation rénale, apportée notamment par G01 → C0188 → C0189 → modulation de C0184 | G01 / G10 / L04 | Distinguer détection tissulaire, signal circulant et effet différé ; ne pas substituer une mesure périphérique unique à l’état local. |
| K0040 | Sortie de globules rouges C0055 par retrait physiologique → filière C0191/C0194 et C0195 | G10 | Séparer retrait des cellules et devenir de leurs composants ; ne pas dupliquer une cellule retirée dans deux organes. |
| K0041 | C0198 → fer recyclé vers C0196 ou C0197 → C0184 → C0198 | G10 | Garder masse de fer transportée et stockée ; ne pas traiter la transferrine comme un flux de fer à elle seule. |
| K0042 | Apport intestinal C0199 → C0196 ; produits non ferreux de l’hème vers C0200 | G05 / G10 / G16 | Distinguer apport externe et recyclage interne ; ne pas assimiler les bilans du fer et des pigments biliaires. |
| K0043 | C0055/C0056 et volume sanguin → C0201/C0202 et capacité de transport G01 | G01 / G03 / G10 / L04 | Un changement de volume peut modifier une concentration sans changer le nombre de cellules ; distinguer quantité d’hémoglobine et saturation. |
| K0044 | C0182 → C0203 → C0058 ; C0204 indique une autre branche | G10 | Repères seulement : ne pas inclure plaquettes ou leucocytes dans la production érythrocytaire, ni annoncer une simulation de l’hémostase. |

**Frontières :** modèle adulte sain seulement comme cible. Les sites de production prénataux et postnataux, l’évolution des proportions de moelle active avec l’âge, les stades cellulaires et les références quantitatives pour la maturation restent à inventorier. La boucle relie des échelles de temps différentes ; aucun coefficient ni délai universel n’est fixé à ce stade. Le registre ne représente encore ni les lignées complètes ni les maladies du sang.

## 10. Sixième tranche : barrières épithéliales, spécialisations locales

[Registre numéroté C0205–C0229](P01_REGISTRE_J0_BARRIERES_EPITHELIALES.tsv) : **25 nouvelles fiches** (6 candidates distinctes, 13 agrégées, 6 reportées), soit **229 fiches** sur six tranches (84 distinctes, 95 agrégées, 50 reportées), toutes non évaluées dans le logiciel.

Sources : [TA2 partie V, chapitre 16](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=58) pour l’inventaire tégumentaire. OpenStax 2e, [épithéliums (4.2)](https://openstax.org/books/anatomy-and-physiology-2e/pages/4-2-epithelial-tissue), [couches de la peau (5.1)](https://openstax.org/books/anatomy-and-physiology-2e/pages/5-1-layers-of-the-skin), [voies aériennes (22.1)](https://openstax.org/books/anatomy-and-physiology-2e/pages/22-1-organs-and-structures-of-the-respiratory-system) et [absorption (23.7)](https://openstax.org/books/anatomy-and-physiology-2e/pages/23-7-chemical-digestion-and-absorption-a-closer-look). Ces renvois pédagogiques ne remplacent pas le dépouillement de la Terminologia Histologica.

| ID | Flux ou signal dans le sens écrit | Groupe | Contrôle de conception |
|---|---|---|---|
| K0045 | C0211 → C0212 → C0214 → desquamation à C0222 | G09 | Séparer renouvellement, différenciation et sortie ; C0213 n’est pas obligatoire hors des régions de peau épaisse. |
| K0046 | C0218 → interstitium local C0158 → échanges à C0217 vers C0206 | G08 / G09 | Le compartiment de perfusion reste dermique ; ne pas créer un lit capillaire épidermique. |
| K0047 | Passage passif d’eau vers C0222, limité par C0214 | G03 / G09 | Tenir ce flux distinct de la sécrétion sudorale C0220 et du retrait de matière par desquamation. |
| K0048 | C0130 → C0134/C0133 → C0224 vers compartiments sanguin ou lymphatique selon la matière | G05 / G09 | Raccord de K0023/K0024, pas un deuxième transport ; la polarité C0223 est commune, pas la perméabilité. |
| K0049 | Sécrétion locale C0225 vers la lumière digestive, distincte de l’absorption par C0133 | G05 / G09 | Distinguer transits luminal et transépithélial ; pas de bilan supplémentaire sans stock ni source définie. |
| K0050 | C0228 contribue au film C0229 ; déplacement luminal par C0227 | G02 / G09 | Distinguer production et transport mucociliaire ; C0050, l’épithélium alvéolaire, n’emploie pas ce même mécanisme. |
| K0051 | Contrat d’interface C0223 appliqué séparément à C0206, C0133 et C0226 | G09 / L04 | Comparer les signatures fonctionnelles attendues sans transférer des paramètres d’un tissu à l’autre ni créer un stock commun. |

**Frontières :** aucune hypothèse de perméabilité ou renouvellement identique entre peau, voies aériennes et intestin. Les subdivisions régionales, annexes tégumentaires, tissus mammaires, transitions néonatales, vieillissement sain et réparation non infectieuse restent ouverts. La prochaine revue doit contrôler les référentiels histologiques et la couverture par âge avant de proposer un pourcentage.

## 11. Variations saines d’âge : premières références

La [matrice de preuves par âge](P01_VARIATIONS_SAINES_AGE_J0.md) distingue neuf profils, dont la période prénatale et la transition à la naissance. Sept fiches V décrivent les observables à contrôler sur G01–G05, avec quatre références repérées et trois fiches à sourcer. Rien n’est validé comme profil complet. Ces fiches ne s’ajoutent ni au compteur anatomique C ni à celui des liens K.

## 12. Frontières abdomino-pelviennes

Le [registre C0230–C0237](P01_REGISTRE_J0_COMPARTIMENTS_ABDOMINOPELVIENS.tsv) ajoute huit fiches, dont sept agrégées et une candidate distincte. Total : **237 fiches** (85 distinctes, 102 agrégées, 50 reportées), toutes non évaluées dans le logiciel. Voir l’[audit TA2 du chapitre 10](P01_AUDIT_TA2_CH10_ABDOMINOPELVIEN.tsv) pour les 152 entrées externes et la différence entre une décision et une fiche de développement.

| ID | Relation orientée et grain | Groupe | Contrôle de conception |
|---|---|---|---|
| K0052 | C0230 → C0231/C0232 : subdivisions de repérage | G03 / G05 / G14 | Relation de contenance, pas transfert de matière ; les cadres ne deviennent pas des réservoirs superposés. |
| K0053 | C0234 borde C0233 ; C0130 conserve une lumière propre | G05 | Distinguer enveloppe, cavité et lumière digestive ; pas de mélange par voisinage. |
| K0054 | C0235 → C0236/C0237 ; C0072/C0073 se rattachent à C0236 | G03 / G16 | Les repères rétropéritonéaux ne rajoutent pas de reins ni de débit au trajet de filtration. |
| K0055 | C0085 se rattache à la frontière pelvienne C0232/C0237 ; C0120 reste le flux rénal | G03 / G14 | Ne pas assimiler contenu vésical, espace périvésical et effluent à des stocks identiques. |

Ces quatre liens sont topologiques et non des preuves d’échange. Les sous-espaces locaux, attaches et profils pelviens restent à revoir ; aucun flux n’est déduit de leur seule proximité. Le compteur K atteint **55 liens documentés**.

## 13. Repères endocriniens : organes, tissus et signaux

[Registre C0238–C0249](P01_REGISTRE_J0_REPERES_ENDOCRINIENS.tsv) : **12 fiches** (1 distincte, 7 agrégées, 4 reportées). Total : **249 fiches** (86 distinctes, 109 agrégées, 54 reportées), toutes non évaluées dans le logiciel. Voir l’[audit TA2 endocrinien](P01_AUDIT_TA2_CH11_ENDOCRINIEN.tsv) pour les entrées externes. Le [chapitre OpenStax 17](https://openstax.org/books/anatomy-and-physiology-2e/pages/17-chapter-review) et [sa section hypothalamo-hypophysaire](https://openstax.org/books/anatomy-and-physiology-2e/pages/17-3-the-pituitary-gland-and-hypothalamus) motivent les distinctions fonctionnelles. Les signaux existants C0111–C0115, C0151–C0152 et C0189 ne sont pas redéfinis.

| ID | Flux, signal ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0056 | C0242 → C0241 dans C0240 → libération circulante C0112 → C0098 | G03 / L03 | Distinguer synthèse hypothalamique et libération postérieure ; raccorder K0017 une seule fois au bilan d’eau. |
| K0057 | C0246 → cortex C0110 et médullosurrénale C0247, deux régions | G03 / G07 | C0111 rejoint le bras cortical existant K0016 ; pas d’aldostérone attribuée à la médullosurrénale. |
| K0058 | C0245 → signal C0248 → cible rénale C0071 et cibles osseuses à détailler | G03 / G11 | Relation fonctionnelle proposée : distinguer variation du signal et bilan du calcium ; pas une preuve de l’axe minéral. |
| K0059 | Axe hypothalamus C0242 → adénohypophyse C0239 → thyroïde C0244 → signal C0249 ; retours à détailler | G07 | Répertorier les relais manquants avant tout essai ; ne pas assimiler concentration hormonale et dépense énergétique. |

Les organes pouvant sécréter sans appartenir au chapitre TA2 des glandes endocrines gardent leurs propres fiches : îlots C0150 au chapitre digestif, rein C0071/EPO C0189 et cœur C0001/peptide C0115. Un paraganglion situé dans ce chapitre n’est pas assimilé à une nouvelle boucle endocrine ; voir les liens respiratoires existants pour C0068/C0069. Les localisations fines, les trajectoires saines d’âge et les valeurs quantitatives restent ouvertes. Total : **59 liens documentés**.

## 14. Vaisseaux génériques et fluides

[Registre C0250–C0259](P01_REGISTRE_J0_VAISSEAUX_GENERIQUES.tsv) : **10 nouvelles fiches** (2 distinctes, 3 agrégées, 5 reportées), soit **259 fiches** (88 distinctes, 112 agrégées, 59 reportées). [TA2 partie IV](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=4) fournit les renvois et [OpenStax 20.1](https://openstax.org/books/anatomy-and-physiology-2e/pages/20-1-structure-and-function-of-blood-vessels) situe structure et fonction. Aucun statut logiciel n’a changé.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0060 | C0252 → réseau du type C0253 → C0254 ; C0259 est une connexion alternative | G01 / G08 | Comparer le débit total aux débits de branches ; un pont ne crée pas de deuxième volume de perfusion. |
| K0061 | C0250 représente le mélange de C0054, C0055, C0057 et C0058 | G01 / G10 | Ne pas sommer des concentrations avec des volumes ; ne pas ajouter le repère du sang total à ses composants comme stock séparé. |
| K0062 | C0251 est le fluide de la famille de compartiments C0180, rejoint le sang aux sorties déjà cartographiées | G05 / G08 | Vérifier le transfert à une frontière unique par sortie et éviter le double comptage avec K0035–K0037. |
| K0063 | C0255–C0257 décrivent des couches possibles ; C0258 et C0165 modulent des trajets distincts | G08 | Ne pas imposer trois tuniques au capillaire, ni la même valvule au vaisseau sanguin et au collecteur lymphatique. |

Total : **63 liens**. Cette tranche est générique : les branches par territoire et la géométrie des connexions restent à recenser, et ne sont pas déduites des classes. Voir [audit du début du chapitre 12](P01_AUDIT_TA2_CH12_VAISSEAUX_GENERIQUES.tsv).

## 15. Vaisseaux pulmonaires et transition à la naissance

[Registre C0260–C0261](P01_REGISTRE_J0_TRANSITION_ARTERIELLE.tsv) : deux fiches reportées, une pour le canal artériel et l’autre pour son repère ligamentaire. Total interne : **261 fiches** (88 distinctes, 112 agrégées, 61 reportées). Les vaisseaux principaux sont raccordés aux fiches C0020–C0025 existantes, sans créer de double entrée. Voir l’[audit des vaisseaux pulmonaires](P01_AUDIT_TA2_CH12_VAISSEAUX_PULMONAIRES.tsv) et la [preuve documentaire V0001](P01_VARIATIONS_SAINES_AGE_J0.md), limitée aux nouveau-nés à terme et à l’observable étudiée.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0064 | C0020 → C0021/C0022 → C0023 → C0024/C0025 → C0004 | G01 | Raffinement de K0006, pas un deuxième débit. Séparer divisions artérielles, échange capillaire et veines de retour ; ne pas imposer une topologie de branche universelle. |
| K0065 | C0260 relie les territoires artériel pulmonaire et aortique dans les états prénatal et de transition ; C0261 est un repère postnatal distinct | G01 / G15 / L06 | Définir les frontières selon AGE-00/AGE-01, sans fixer par défaut un sens ou un débit constant. Le ligament ne devient jamais une voie de flux dans le modèle de référence. |

Total : **65 liens documentés**. Ni la transition complète ni son calendrier par profil ne sont validés ; cette tranche n’ajoute pas de simulation.

## 16. Circulation coronaire et retour veineux cardiaque

[Registre C0262–C0264](P01_REGISTRE_J0_DRAINAGE_CORONAIRE.tsv), trois fiches (une candidate distincte et deux reportées). Total : **264 fiches** (89 distinctes, 112 agrégées, 63 reportées). [TA2 partie IV](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=12) nomme les vaisseaux ; [OpenStax 19.1](https://openstax.org/books/anatomy-and-physiology-2e/pages/19-1-heart-anatomy#) distingue le drainage par le sinus et le retour direct dans l’oreillette droite.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0066 | Racine aortique, frontière de C0026 → C0030/C0031 → C0262 | G01 / G08 | Séparer apport du myocarde et flux systémique déjà inclus ; territoires de branche et variations anatomiques encore ouverts. |
| K0067 | C0262 → réseau veineux du sinus C0032 → C0002 ; voie C0263 → C0002 sans passer par C0032 | G01 | Ne pas forcer tout le retour dans le sinus ; C0264 reste une voie intramurale à détailler. Conserver un seul bilan du débit de perfusion et de ses retours. |

**67 liens documentés**. Les sinus de la racine aortique appartiennent aux structures de distribution, tandis que le sinus coronaire est un collecteur veineux de retour. L’[audit des vaisseaux cardiaques](P01_AUDIT_TA2_CH12_VAISSEAUX_CARDIAQUES.tsv) ne valide ni une mesure de perfusion ni un modèle local de la paroi.

## 17. Segments de l’aorte et départs viscéraux

[Registre C0265–C0273](P01_REGISTRE_J0_SEGMENTS_AORTIQUES.tsv) : **9 fiches** (8 agrégées, 1 reportée), soit **273 fiches** (89 distinctes, 120 agrégées, 64 reportées). Source : [TA2 partie IV](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=14). Le registre digestif rattache désormais l’apport artériel C0140 au foie C0139, et non à la veine porte C0138 : ces deux apports ne sont ni sur le même trajet ni la même quantité. Aucun changement de code ou de qualification.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0068 | C0026 est le cadre de C0265 → C0266 → C0267 ; C0268 puis C0269 sont des portions descendantes | G01 | Ne comptabiliser les stocks qu’au grain choisi ; l’aorte entière n’est pas un segment supplémentaire en série. |
| K0069 | C0269 → C0270/C0271/C0272 → territoires digestifs ; vers C0140 par le bras hépatique documenté | G05 / G16 | Ne pas joindre tous ces départs à un seul organe ; distinguer branche artérielle hépatique, retour porte C0138 et bifurcations locales. |
| K0070 | C0269 → C0104 vers K0011 ; C0273 clôt la tranche anatomique, sans créer de flux rénal terminal | G01 / G03 | Un départ rénal est en amont de la microcirculation rénale ; ne pas assimiler branche accessoire et simple augmentation du débit nominal. |

Total **70 liens documentés**. Les subdivisions distales, variantes et territoires ne sont pas validés ; l’[audit de la tranche aortique](P01_AUDIT_TA2_CH12_AORTE.tsv) s’arrête à la bifurcation.

## 18. Organes lymphoïdes : distinguer structure, transit et maturation

Le [registre C0274–C0278](P01_REGISTRE_J0_ORGANES_LYMPHOIDES.tsv) ajoute cinq fiches : deux agrégées et trois reportées. Total : **278 fiches** (89 distinctes, 122 agrégées, 67 reportées), toutes non évaluées dans le logiciel. L’[audit anatomique TA2](P01_AUDIT_TA2_CH13_LYMPHOIDE.tsv) rapproche aussi les fiches existantes de la moelle, de la rate et des ganglions sans les dupliquer.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0071 | Précurseurs issus de la moelle C0182 → thymus C0274 → apport de cellules T au compartiment circulant | G10 / G09 | Séparer apport de précurseurs, maturation et sortie. Pas de nouvelle série de débit ni de raccourci à partir du drainage K0033. Cortex C0275 et médulla C0276 sont des repères anatomiques, pas des cinétiques validées. |

**71 liens documentés.** L’[étude histologique de Bertho et al.](https://pubmed.ncbi.nlm.nih.gov/9259769/) couvre des prélèvements de 26 donneurs sains, d’environ une semaine à 49 ans ; elle ne permet pas de renseigner la trajectoire après 49 ans. L’[analyse de Ye et Kirschner](https://pubmed.ncbi.nlm.nih.gov/11994448/) montre pourquoi la concentration de TREC n’est pas assimilable à un débit thymique : la division périphérique influe elle aussi sur cet indicateur. Ne pas renseigner les profils prénatal et âgé à partir de ces seules données.

## 19. Distribution iliaque et repères ombilicaux

[Registre C0279–C0286](P01_REGISTRE_J0_AXES_ILIAQUES.tsv) : **8 nouvelles fiches** (4 agrégées et 4 reportées), soit **286 fiches** (89 distinctes, 126 agrégées, 71 reportées). [Audit des axes iliaques](P01_AUDIT_TA2_CH12_AXES_ILIAQUES.tsv). Aucun état logiciel n’est qualifié.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0072 | C0269 → sortie de bifurcation C0273 → C0280 → C0281 ou C0282, par côté | G01 | C0273 est un repère, pas un volume supplémentaire ; ne pas forcer la branche médiane C0279 à passer par un axe iliaque. Les branches distales et variantes restent à établir. |
| K0073 | C0281 → C0283 ; distinguer les repères C0284, C0285 et C0286 dans le modèle de transition | G15 | Ce lien n’autorise ni un flux placentaire postnatal ni l’oblitération de toute l’artère : vérifier les chemins perméables par profil avant toute paramétrisation. |

**73 liens documentés.** L’artère ombilicale, ses portions et le reliquat ligamentaire ne sont pas quatre vaisseaux en série.

## 20. Axes carotidiens : distribution, signaux et connexions

[Registre C0287–C0295](P01_REGISTRE_J0_AXES_CAROTIDIENS.tsv) : **9 fiches**, quatre agrégées et cinq reportées. Total : **295 fiches** (89 distinctes, 130 agrégées, 76 reportées). [Audit des carotides](P01_AUDIT_TA2_CH12_CAROTIDES.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0074 | C0287 → repère C0289 → C0290 et C0291, par côté | G01 | Ne pas compter la bifurcation comme un volume ; distinguer départs intracrâniens et extracrâniens sans imposer des fractions fixes. |
| K0075 | Pression locale dans la paroi au repère C0288 → information baroréceptrice distincte du trajet C0068 → K0008 | G12 / G02 | Deux signaux distincts : l’un lié à la pression de paroi, l’autre aux gaz sanguins. Ne pas remplacer l’un par l’autre ni comptabiliser un débit dans le signal. |
| K0076 | C0291 → départs C0292/C0293/C0294 ; interfaces de communication C0295 à établir séparément | G01 | Le cercle relie des segments, pas des territoires entiers. Tester la connectivité et les sens de débit selon la configuration avant de supposer une compensation. |

Total **76 liens**. Aucun paramètre de débit, variante anatomique ou effet fonctionnel n’est validé par le seul inventaire.

## 21. Distribution médullaire et vertébrobasilaire

[Registre C0296–C0303](P01_REGISTRE_J0_AXES_MEDULLAIRES_VERTEBROBASILAIRES.tsv) : **8 fiches**, cinq agrégées et trois reportées. Total : **303 fiches** (89 distinctes, 135 agrégées et 79 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_AXES_MEDULLAIRES_VERTEBROBASILAIRES.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0077 | Apports par niveau C0298 → axes longitudinaux C0296/C0297, selon la connexion documentée | G01 | Ne pas relier d’office chaque branche radiculaire aux axes ni attribuer le même apport à chaque niveau. Tenir distinctes la perfusion du tissu médullaire et la distribution radiculaire. |
| K0078 | Subclavières C0299 → vertébrales C0300 → confluence C0302 → basilaire C0301 → C0303, avec raccord à C0295 selon la configuration | G01 | Ne pas imposer des apports égaux, un seul chemin vers le tissu ou un cercle complet. Les branches locales en amont et le débit terminal doivent rester séparés. |

**78 liens documentés**, pas d’état logiciel vérifié.

## 22. Branches subclavières du thorax et du cou

[Registre C0304–C0309](P01_REGISTRE_J0_BRANCHES_SUBCLAVIERES.tsv) : **6 fiches**, trois agrégées et trois reportées, soit **309 fiches** (89 distinctes, 138 agrégées, 82 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_BRANCHES_SUBCLAVIERES.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0079 | C0299 → C0304 → C0305 vers C0274 ; C0306 est une branche vers la paroi, pas un trajet vers le thymus | G01 / G09 | L’apport sanguin est distinct de la maturation et de la sortie cellulaire K0071 ; ne pas assimiler un trajet artériel documenté à la totalité de la perfusion. |
| K0080 | C0299 → C0307/C0309 ; C0307 → C0308 vers C0244 | G01 / G07 | Garder indépendants apport sanguin, production hormonale et transport du signal ; ne pas assimiler un départ cervical local à une afférence médullaire effective de K0077. |

**80 liens documentés** ; aucune variante ni perfusion validée.

## 23. Distribution artérielle du membre supérieur

[Registre C0310–C0316](P01_REGISTRE_J0_ARTERES_MEMBRE_SUPERIEUR.tsv) : **7 fiches**, quatre agrégées et trois reportées, soit **316 fiches** (89 distinctes, 142 agrégées, 85 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_MEMBRE_SUPERIEUR.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0081 | C0299 → C0310 → C0311 → C0312 ou C0313, par côté | G01 | Garder les branches locales intermédiaires distinctes ; la division distale ne suffit pas à imposer la position de chaque bifurcation ou le partage du débit. |
| K0082 | C0312/C0313 → connexions avec C0314 et C0315 selon l’anatomie documentée ; C0316 n’est pas implicite | G01 | Décrire séparément les deux arcades et leur continuité avant de permettre un passage entre axes ; ne pas supposer que deux trajets visibles assurent une compensation. |

**82 liens documentés**, aucune continuité distale physiologiquement vérifiée par ce registre.

## 24. Distribution artérielle du membre inférieur

[Registre C0317–C0324](P01_REGISTRE_J0_ARTERES_MEMBRE_INFERIEUR.tsv) : **8 fiches**, cinq agrégées et trois reportées, soit **324 fiches** (89 distinctes, 147 agrégées, 88 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_MEMBRE_INFERIEUR.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|---|
| K0083 | C0282 → C0317, puis trajet vers C0319 distinct de la branche C0318 | G01 | Ne pas mettre la branche profonde en série avec l’axe principal ; distinguer les branches locales de cuisse et les connexions périarticulaires. |
| K0084 | C0319 vers C0320/C0322 ; C0320 → C0321 ; raccords plantaires de C0324 selon l’anatomie documentée | G01 | Représenter la distribution fibulaire C0323 sans en déduire une origine identique dans tous les cas. Garder les voies dorsale et plantaire distinctes avant de tester leurs connexions. |

**84 liens documentés** ; aucune continuité locale ou variante déclarée fonctionnelle.

## 25. Retour cave supérieur : réseau azygos et confluence brachiocéphalique

[Registre C0325–C0333](P01_REGISTRE_J0_RETOUR_CAVE_SUPERIEUR.tsv) : **9 fiches**, quatre agrégées et cinq reportées, soit **333 fiches** (89 distinctes, 151 agrégées, 93 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_RETOUR_CAVE_SUPERIEUR.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0085 | C0330/C0331 → C0325 → C0027 → C0002, raccord de K0001 | G01 | C0325 décrit une confluence, pas un volume ajouté. Le sang qui rejoint l’oreillette n’est compté qu’une fois ; les retours lymphatiques K0037 restent des flux distincts à leur frontière d’entrée. |
| K0086 | C0328/C0329 → réseau de C0326 → repère terminal C0327 → C0027 dans la configuration à vérifier | G01 | Préserver les voies côté et niveau séparées ; ne pas imposer une chaîne unique de communication ni ajouter les affluents au retour total déjà comptabilisé. |
| K0087 | C0274 → C0332 et C0244 → C0333, vers leurs collecteurs de la tranche selon la configuration | G01 / G09 / G07 | Ne pas confondre drainage veineux avec émission de cellules T ou sécrétion hormonale ; les apports K0079/K0080 ne fixent pas une symétrie du retour. |

**87 liens documentés** ; aucune configuration ou valeur de débit validée.

## 26. Retour cervicocrânien et circuit porte local

[Registre C0334–C0344](P01_REGISTRE_J0_RETOUR_CERVICOCRANIEN.tsv) : **11 fiches**, trois agrégées et huit reportées, soit **344 fiches** (89 distinctes, 154 agrégées, 101 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_RETOUR_CERVICOCRANIEN.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0088 | C0344 → C0340 → réseau C0336, via confluence C0339 et trajets C0338/C0337 selon la configuration, puis C0334 | G01 | Ne pas forcer une répartition égale ni une confluence perméable à toute branche ; séparer drainage profond et autres affluents. |
| K0089 | C0334 → C0330/C0331 par côté ; C0335 et les voies C0343/C0341 sont des rattachements locaux conditionnels | G01 / G08 | Ne pas assimiler veine et artère ophtalmiques, ni inventer une route orbitofaciale unique. Ne pas dupliquer le retour lymphatique K0037 si sa frontière est détaillée. |
| K0090 | C0242 → signal transporté dans C0342 → C0239 | G07 | Distinguer transport porte local, signal endocrine produit et drainage général ; ne pas appliquer à la neurohypophyse C0240 la même relation par défaut. |

**90 liens documentés** ; pas de configuration de drainage qualifiée.

## 27. Retour vertébral, cervical superficiel et du membre supérieur

[Registre C0345–C0352](P01_REGISTRE_J0_RETOUR_VERTEBRAL_MEMBRE_SUPERIEUR.tsv) : **8 fiches**, cinq agrégées et trois reportées, soit **352 fiches** (89 distinctes, 159 agrégées, 104 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_RETOUR_VERTEBRAL_MEMBRE_SUPERIEUR.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0091 | Retours régionaux → réseau C0345/C0346 → connexions segmentaires à établir | G01 | Ne pas construire le drainage en renversant K0077 ; vérifier les niveaux, affluents et communications avant toute attribution de flux. |
| K0092 | C0352 → C0349 → C0347 → C0330/C0331 par côté ; C0348 et les voies C0350/C0351 sont des arrivées à expliciter | G01 / G08 | Séparer trajets superficiels et profonds et vérifier leurs jonctions. La convergence vers le collecteur cave ne constitue pas un nouveau flux indépendant de K0085. |

**92 liens documentés** ; aucun débit ou variante déclaré fonctionnel.

## 28. Retour cave inférieur : reins, foie et pelvis

[Registre C0353–C0360](P01_REGISTRE_J0_RETOUR_CAVE_INFERIEUR.tsv) : **8 fiches**, quatre agrégées et quatre reportées, soit **360 fiches** (89 distinctes, 163 agrégées, 108 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_RETOUR_CAVE_INFERIEUR.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0093 | C0141 → C0353/C0354/C0355 selon configuration → C0028, détail de C0142 dans K0025 | G05 / G16 | Distinguer sortie veineuse, arrivée porte C0138 et apport artériel ; ne pas additionner le détail à l’agrégat. |
| K0094 | Lit rénal → C0356/C0357 → C0028 ; C0109 est la représentation agrégée | G03 / G16 | Conserver latéralité et conditions de drainage ; les sorties veineuses ne sont pas la sortie urinaire C0120. |
| K0095 | C0360 → C0359 → C0358 → C0028, par côté jusqu’à la confluence | G01 | Ne pas compter la confluence comme une troisième veine iliaque. Les branches non démontrées ne reçoivent pas de débit par défaut. |

**95 liens documentés** ; aucun débit ou variante déclaré fonctionnel.

## 29. Retour du membre inférieur, système porte et débouchés lymphatiques

[Registre C0361–C0370](P01_REGISTRE_J0_RETOUR_DISTAL_PORTE.tsv) : **10 fiches**, cinq agrégées et cinq reportées, soit **370 fiches** (89 distinctes, 168 agrégées, 113 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH12_RETOUR_DISTAL_PORTE_LYMPHE.tsv). Les troncs lymphatiques déjà décrits C0137 et C0173–C0178 sont réutilisés.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0096 | C0363 → C0362 → C0361 → C0359 ; C0364 et C0365 rejoignent le réseau selon la configuration | G01 | Séparer retour superficiel et profond ; n’ajouter aucun flux au retour cave déjà comptabilisé. |
| K0097 | C0366, C0367 et contribution C0368 → C0138 → C0141 | G05 / G10 / G16 | Ne pas forcer une confluence directe identique pour C0368. Ne pas additionner ces affluents au même flux agrégé de K0025. |
| K0098 | C0369 participe au trajet prénatal ; C0370 est le repère du reliquat, pas un conduit postnatal par défaut | G15 | Distinguer ligament rond hépatique, ligament veineux et reste du trajet ombilical ; pas de calendrier de transition déduit des seuls repères. |

**98 liens documentés** ; les relations lymphatiques K0035–K0037 ne sont pas recréées, et aucun état logiciel n’est qualifié.

## 30. Appareils reproducteurs : organes, tissus et interfaces

[Registre C0371–C0385](P01_REGISTRE_J0_APPAREILS_REPRODUCTEURS.tsv) : **15 fiches**, neuf agrégées et six reportées, soit **385 fiches** (89 distinctes, 177 agrégées, 119 reportées). [Audit TA2 de la tranche](P01_AUDIT_TA2_CH09_APPAREILS_GENITAUX.tsv).

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0099 | C0371 → interface tubaire C0372 → C0373, selon l’état considéré | G14 | Ne pas joindre physiquement la gonade et la trompe par un conduit fermé. Séparer états de cycle et anatomie ; les fiches C0375 et C0376 ne sont pas un tissu uniforme. |
| K0100 | C0379 → C0380 → C0381, puis jonctions distinctes avec les apports glandulaires C0382/C0383 | G14 | Séparer transport, apports et interface urétrale C0086 ; ne pas déduire une fonction du simple rattachement topologique. |
| K0101 | C0242 → C0239 → voies gonadiques C0371/C0379, retours à documenter | G07 / G14 | L’âge guide le périmètre des données, pas un simple redimensionnement de l’adulte. Ne rien qualifier pour un profil sans preuve indépendante. |

**101 liens documentés** ; pas de dynamique de cycle, de développement ni de fonction reproductive validée.

## 31. Équilibre, commande du regard et modulation autonome

[Registre C0386–C0393](P01_REGISTRE_J0_BOUCLES_VESTIBULAIRES.tsv) : **8 nouvelles fiches**, quatre agrégées et quatre reportées ; total **393 fiches** (89 distinctes, 181 agrégées, 123 reportées). Les renvois [TA2 partie V](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf) sont ponctuels, pas un audit intégral des chapitres 14 ou 15.

| ID | Flux ou relation orientée | Groupe | Contrôle de conception |
|---|---|---|
| K0102 | Mouvement de tête → C0387 → C0390/C0391 → commande C0392 → mouvement oculaire mesuré | G13 | Comparer mouvement de tête et mouvement oculaire dans le même repère. Ne pas traiter le gain du regard comme une mesure de la posture entière. Voir V0008. |
| K0103 | Signal vestibulaire avec composantes otolithiques C0388/C0389 → C0390/C0391 → voie autonome à préciser, distincte du chemin moteur | G12 / G13 / L05 | Comparer activité sympathique et pression séparément. Ne pas assimiler une mesure nerveuse à un changement de pression ni l’attribuer à un organe otolithique précis sans preuve. C0393 est un repère, pas la localisation du signal enregistré. Voir V0009. |

**103 liens documentés.** G13 et L05 ont désormais des liens directs proposés, sans couverture complète ni état logiciel vérifié.

### Appareil extenseur du genou : transmission et retour proprioceptif

[Registre numéroté C0394–C0401](P01_REGISTRE_J0_APPAREIL_EXTENSEUR_GENOU.tsv) : **8 fiches candidates** (6 agrégées, 2 reportées) et deux liens proposés. Références anatomiques ponctuelles : [TA2 partie II, os, articulations et muscles](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-2.pdf) et [TA2 partie V, nerf fémoral et branches](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=41). Ce sont des repères ciblés, pas un audit intégral de ces chapitres.

| Lien | Trajet à vérifier | Groupe | Critère observable et frontière |
|---|---|---|---|
| K0104 | C0400/C0401 → activation C0394 → transmission C0395 → C0396 → C0397 → C0398 ; mouvement C0399 | G06 / G13 | Comparer activation, couple et angle en conservant posture et charge : un signal de surface EMG ne mesure pas directement la force. Garder la patella et les éléments proximal/distal distincts, sans compter la même transmission deux fois. |
| K0105 | Perturbation de C0397 → étirement de C0394 → afférence et relais spinal à détailler → retour moteur par C0400/C0401 → réaction de C0394 | G06 / G13 | [Étude chez 12 adultes sains, PMID 10391590](https://pubmed.ncbi.nlm.nih.gov/10391590/) : mesure du stimulus, de l’EMG et du couple. [Étude chez 24 participants, PMID 22449943](https://pubmed.ncbi.nlm.nih.gov/22449943/) : EMG et mouvement. Distinguer latence électrique et mouvement ; les deux études n’observent pas directement chaque voie afférente ou le relais spinal. |

La chaîne réflexe ne représente pas encore la commande volontaire ou l’effort prolongé de V0016. Elle ne localise pas exactement les fuseaux ou les relais médullaires et ne qualifie aucun profil d’âge. Décompte courant : **401 fiches, 105 liens**, tous les nouveaux repères restant non évalués dans le logiciel. L’audit exhaustif des plages TA2 précédentes reste à **2 304 identifiants**.

### Bilan minéral : premier trajet calcique, sans extrapolation au phosphate

[Registre numéroté C0402–C0406](P01_REGISTRE_J0_BILAN_CALCIUM.tsv) : **5 fiches candidates** (4 agrégées, 1 reportée). Références fonctionnelles ciblées ; aucun nouveau chapitre anatomique audité.

| Lien | Trajet à vérifier | Groupe | Critère observable et frontière |
|---|---|---|---|
| K0106 | Apport luminal C0402 → interface intestinale C0125 → plasma C0054 ; résidu et sécrétions endogènes à distinguer du flux absorbé | G05 / G11 | [PMID 7962306](https://pubmed.ncbi.nlm.nih.gov/7962306/) compare bilan et traceurs chez des femmes adultes. Une sortie fécale inclut une part endogène : apport moins selles ne suffit pas à isoler l’absorption réelle. |
| K0107 | Plasma C0054 ↔ stock osseux C0405 ; plasma → rein C0071 → calcium urinaire C0406 | G03 / G11 / L04 | Vérifier les quantités et la durée du recueil. [PMID 1585830](https://pubmed.ncbi.nlm.nih.gov/1585830/) distingue pool échangeable estimé et accrétions osseuses ; aucun des deux n’est le stock total. Ne pas additionner la filtration à l’excrétion ni la concentration plasmatique à un stock. |
| K0108 | Calcium ionisé C0403 → signal parathyroïdien C0248 ; branche de retour vers les cibles de K0058 à vérifier | G03 / G11 | [PMID 1861632](https://pubmed.ncbi.nlm.nih.gov/1861632/) sépare expérimentalement variations de calcium ionisé, lié aux protéines et de magnésium ionisé. Une courbe de parathormone ne prouve ni le bilan calcique global ni la part de chaque organe. |

**Reste ouvert :** compartiments du phosphate, dynamique de la vitamine D, autres régulateurs et variations saines d’âge. Les références ne couvrent pas ensemble la boucle complète. Ne pas imposer un gain unique ni une relation fixe entre calcium ionisé et total. Le registre comporte maintenant **406 fiches et 108 liens**, dont les cinq nouveaux repères non évalués. Audit borné TA2 inchangé à **2 304 identifiants**.

### Chaîne surale, cheville et réponse à l’appui

[Registre numéroté C0407–C0415](P01_REGISTRE_J0_TRICEPS_SURAL_CHEVILLE.tsv) : **9 fiches candidates** (7 agrégées, 2 reportées). Sources anatomiques : [TA2 partie II, articulation talocrurale et muscles de la jambe](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-2.pdf), [TA2 partie V, nerf tibial](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=43). Le repère 1912, précédemment reporté lors de l’audit de la plage articulaire, est relié ici à C0413 ; le relevé d’audit reste un instantané.

| Lien | Trajet à vérifier | Groupe | Critère observable et frontière |
|---|---|---|---|
| K0109 | C0408/C0409 → C0410 → C0411/C0412 → couple à C0413, selon posture et appui | G06 | Confronter par phase de marche couple, mouvement et déformation ; [PMID 15845776](https://pubmed.ncbi.nlm.nih.gov/15845776/) distingue les trajectoires des fascicules chez huit hommes. [PMID 27460018](https://pubmed.ncbi.nlm.nih.gov/27460018/) examine le bras de levier pendant la marche. Ne pas additionner une force de C0407 et celles des composants, ni copier la loi du genou. |
| K0110 | Modification de l’appui → changements de charge et de longueur à C0408–C0410 → retour sensoriel à préciser → modulation motrice, C0414/C0415 comme repères | G06 / G13 | [PMID 20032239](https://pubmed.ncbi.nlm.nih.gov/20032239/) observe signaux EMG et mouvements des fascicules chez 19 volontaires. Longueur, charge et réponse électrique n’arrivent pas nécessairement ensemble ; l’étude n’enregistre pas directement un nerf, et ne suffit pas à séparer tous les trajets sensoriels. |

Il reste à distinguer le mouvement sous-talien, les contacts de l’avant-pied et les transferts de charge avant de proposer un segment « pied ». **415 fiches et 110 liens** au registre, dont les neuf nouveaux repères non évalués. **2 395 identifiants** au décompte des plages TA2 auditées ; aucun âge ni couplage qualifié.

## 32. Contrôle croisé de G01/G02 : paroi, air et circulation

[Rapprochement de l’interface air–sang G01](P01_RAPPROCHEMENT_INTERFACE_ALVEOLO_CAPILLAIRE_G01.md) : quatre objets à distinguer, de l’alvéole au transport dans le sang. Les correspondances TH08 et les limites des mesures candidates sont documentées, sans changement de statut.

### Carte de contrôle : de l’activation cardiaque au débit

Raffinement du rapprochement [TH08 H3.09](P01_MATRICE_PERIMETRE_J0.md), pas de nouveaux objets ni de changement de statut. Les [repères valvulaires du folio 85](P01_AUDIT_TH08_H309_FOLIO085.tsv), `H3.09.01.0.04001–04008`, décrivent la valve et ses constituants ; ils ne sont pas quatre identifiants spécifiques ni huit chemins d’écoulement.

| Liaison existante | Frontière proposée pour la mesure | Contrôle indépendant à préparer |
|---|---|---|
| K0001 / C0006, oreillette droite C0002 → ventricule droit C0003 | Tricuspide, entrée du ventricule droit ; le retour veineux en amont et le passage valvulaire ne sont pas un même observable instantané. | Repérer la phase de passage ; vérifier l’entrée nette par cycle sans réattribuer au passage le volume stocké dans l’oreillette. |
| K0002 / C0007, ventricule droit C0003 → tronc pulmonaire C0020 | Valve pulmonaire à la sortie du ventricule, avant la division artérielle et distincte de l’échange C0049. | Distinguer détection de l’éjection, débit sanguin au point de mesure et variation du volume ventriculaire ; le débit ventilatoire n’est pas un substitut. |
| K0006 / C0008, oreillette gauche C0004 → ventricule gauche C0005 | Mitrale, en aval des veines pulmonaires C0024/C0025 ; K0064 décrit un trajet d’amont, pas une deuxième entrée. | Distinguer retour veineux et remplissage du ventricule lorsque le stockage transitoire varie. |
| K0007 / C0009, ventricule gauche C0005 → aorte C0026 | Valve aortique à la sortie du ventricule ; ne pas lui attribuer directement les échanges périphériques de K0007. | Comparer chronologie de l’éjection et variation de volume au même cycle ; distinguer débit instantané et débit moyenné. |

**Chaîne à vérifier, pas à présumer** : les [repères de conduction du folio 86](P01_AUDIT_TH08_H309_FOLIO086.tsv), `H3.09.01.0.05011–05022`, s’attachent à C0016–C0019 ; les repères musculaires `05001–05010` à C0012. Une preuve temporelle devra distinguer (1) un repère d’activation électrique, (2) le mouvement ou la variation de volume de la cavité, (3) le passage valvulaire. Si deux signaux ne sont pas synchronisés, aucune latence n’est calculable ; un ECG seul ne mesure ni l’instant d’ouverture d’une valve ni un débit. Si l’observable est une vitesse et non un débit volumique, documenter la conversion avant de comparer des volumes.

Le bilan de volume à préparer compare, sur une même fenêtre et avec la même convention de signe, entrées nettes moins sorties nettes à la variation du stock. Une égalité entre entrées et sorties pendant un transitoire ne peut pas être exigée sans tenir compte de ce stock. Ce contrôle n’établit ni les propriétés des feuillets, ni une tolérance chiffrée, ni la transférabilité à un autre âge. Aucune source indépendante avec les trois mesures synchronisées n’est qualifiée ici.

### V0026 · Cœur sain : distinguer repère électrique, mouvement et passage du sang

**Preuve candidate**, G01, C0012 et C0016–C0019 pour l’activation et le mouvement ; C0008/K0006 pour le passage mitral. Aucun profil d’âge qualifié.

| Source primaire | Observables et synchronisation | Limite pour le contrôle |
|---|---|---|
| [Grondin et al., 2024](https://doi.org/10.1371/journal.pone.0313410) | 16 jeunes volontaires analysés sur 20 recrutés ; échographie volumique rapide avec ECG simultané. Pour un battement, début du raccourcissement local obtenu à partir de la déformation et repéré par rapport au début de P (oreillettes) ou de QRS (ventricules). | Le raccourcissement n’est pas une cartographie électrique locale mesurée directement ; la déformation du tissu n’est pas la variation de volume sanguin. Pas de débit valvulaire mesuré pour fermer le bilan. L’article est sous licence ouverte ; les données individuelles ne sont pas publiques. |
| [Lee et al., 1990](https://pubmed.ncbi.nlm.nih.gov/2144990/) | Groupe sain de 44, distinct des groupes cliniques de l’étude. Le mode M repère la séparation des feuillets mitraux ; le Doppler repère le début du passage. ECG et phonocardiogramme servent de repères simultanés aux enregistrements ; ne pas supposer que toutes les modalités proviennent d’un unique battement. | Dans ce groupe, le début du passage repéré au Doppler survenait en moyenne 25 ms après la séparation lue en mode M. Cet écart dépend de la définition et de la méthode ; ne pas en faire une tolérance universelle, une mesure de débit volumique ou un résultat applicable aux autres valves. Séries individuelles et droits non vérifiés. |

**Contrôle proposé** : retenir deux comparaisons séparées, ECG–mouvement et ouverture visible–début du passage. Conserver pour chacune le repère, la méthode et la fenêtre de mesure. Ne pas reconstituer une trajectoire d’un même cœur en joignant les deux populations ; pour vérifier sur un même cycle les trois observables et le bilan de volume, il faut une autre série qui les rassemble. Aucune donnée individuelle demandée ou importée ; aucun changement logiciel.

L’[audit de la cage thoracique](P01_AUDIT_TA2_CH02_SQUELETTE_THORACIQUE.tsv) décrit les pièces ; celui des [jonctions thoraciques](P01_AUDIT_TA2_CH03_JONCTIONS_THORAX.tsv) décrit leurs interfaces. Les deux inventaires ne sont ni deux modèles de la même articulation ni des mesures de ventilation.

| Question de contrôle | Ancrage existant | Référence candidate | Limite avant qualification |
|---|---|---|---|
| Le changement de posture est-il visible dans la répartition des mouvements de la paroi en respiration calme ? | G02, K0009 : actuation et volume, paroi et débit à lire séparément | [V0020 — posture et respiration calme](P01_V0020_PREUVE_PAROI_THORACIQUE_POSTURE.md) | Vérifier les séries appariées, les compartiments et la variabilité. Une mesure de surface ne valide pas les forces internes. |
| Le mouvement du diaphragme est-il distingué de son activation et du volume inspiré ? | G02 / K0009 | [V0021 — diaphragme, pression et volume](P01_V0021_PREUVE_DIAPHRAGME_PRESSION_VOLUME.md) | Comparer chaque côté et posture séparément ; l’épaisseur locale ne mesure ni excursion, ni force. |
| Le modèle distingue-t-il une hausse de ventilation d’une hausse de débit cardiaque au début d’un effort ? | G01/G02, G06 et L02 ; K0003 pour le trajet d’air, K0006 pour le retour pulmonaire, K0010 pour la boucle | [V0019 — mesures conjointes au début de l’effort](P01_V0019_PREUVE_CARDIORESPIRATOIRE_DEBUT_EFFORT.md) | Contrôler fenêtres et observables de la publication ; trois sujets au vélo, aucun profil d’âge qualifié. Corrélation n’est pas preuve de causalité. |
| Le changement de charge conserve-t-il des dynamiques distinctes pour le débit cardiaque, la ventilation minute et la consommation d’oxygène ? | G01/G02 et G06/L02 ; K0003, K0004 et K0010 | [V0022 — physiologie à deux charges d’effort](P01_V0022_EFFORT_GRADUE_VENTILATION_DEBIT_ECHANGES.md) | Même protocole pour les trois mesures dans l’étude principale, mais résolutions différentes. Accès et droits des séries non établis ; aucune qualification. |
| Le modèle sépare-t-il les variations normales d’âge des écarts de charge à l’effort ? | G01/G02 et G06/L02, décomposition de la charge et des variables respiratoires et circulatoires | [V0023 — variations d’âge à l’effort](P01_V0023_EFFORT_GRADUE_VARIATIONS_AGE.md) | Comparer chaque cohorte dans son protocole ; données à 80 ans non couvertes, aucun profil qualifié. |
| Les résultats d’effort ponctuel au grand âge sont-ils distingués du vieillissement suivi dans le temps ? | AGE-08 / G01–G02 | [V0025 — grand âge, effort et suivi](P01_V0025_GRAND_AGE_EFFORT_ET_SUIVI.md) | Octogénaires actifs et cohorte longitudinale distincts ; aucune série conjointe ni aucun profil AGE-08 qualifiés. |
| La transition à la naissance est-elle séparée du repos postnatal ? | AGE-01 / G01–G02 ; saturation préductale et fréquence, selon instrument et temps depuis la naissance | [V0024 — transition cardio-respiratoire à terme](P01_VARIATIONS_SAINES_AGE_J0.md#v0024--transition-cardio-respiratoire-à-terme-premières-minutes-age-01--g01g02) | Comparer les protocoles sans fusion de cohortes ; ni ventilation ni débit cardiaque vérifiés, profil non qualifié. |
| Le canal artériel distingue-t-il les deux sens de passage de la fermeture fonctionnelle ? | AGE-01 / G01–G15 / L06 ; C0260, K0065 | [V0027 — flux et fermeture du canal](P01_VARIATIONS_SAINES_AGE_J0.md#v0027--canal-artériel--flux-bidirectionnel-et-fermeture-fonctionnelle-age-01--g01g15--l06) | Deux fenêtres et cohortes distinctes ; bilan net, signal détectable et fermeture anatomique non interchangeables. |

Ces références ont des protocoles et des sujets distincts. **Ne pas composer une trajectoire synthétique en joignant leurs séries**, ni utiliser une fréquence cardiaque comme mesure du débit. Le scénario de respiration calme servirait d’abord à contrôler la composante mécanique de G02 ; le début d’effort est un contrôle distinct de couplage, pas un remplacement. Garder les mêmes C et K : ce rapprochement documentaire ne crée ni fiche d’implémentation, ni décision approuvée, ni critère V1 validé. J0 reste ouvert.

## 33. Transition interatriale : une liaison distincte du canal artériel

[Registre C0416–C0418](P01_REGISTRE_J0_TRANSITION_INTERATRIALE.tsv). Les positions [TA2 3964–3968, p. 180](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf#page=6) séparent le septum existant C0011, la fosse droite et son rebord regroupés en C0417, le foramen C0416 (entrée parenthésée dans TA2) et sa valvule C0418. Ce sont des repères anatomiques, pas trois conduits ni une assertion de perméabilité. Les trois fiches sont reportées pour le moteur ; total 418 fiches (89 distinctes, 198 agrégées, 131 reportées).

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0111 | C0002 ↔ C0004 via C0416 ; C0418 décrit la limite mobile et C0417 le repère anatomique  | G01 / G15 / L06 | Distinguer phase du cycle, sens observé et signal détectable. Ce transfert est interne aux deux oreillettes : ce qui sort d’un côté entre de l’autre, sans nouveau réservoir. L’état interatrial ne se déduit jamais de l’état artériel K0065. |

### V0028 · Flux interatrial à terme après la naissance

- [Hiraishi et al., 1991](https://pubmed.ncbi.nlm.nih.gov/1993129/) : Doppler couleur et pulsé en série, 36 nouveau-nés à terme dans le groupe sain, du premier examen dans l’heure au quatrième ou cinquième jour. Le flux est surtout orienté de gauche à droite, avec des épisodes en sens inverse selon la phase. À la dernière fenêtre, 17 ont encore un signal interatrial, alors que le canal artériel est fermé dans ce groupe. Le groupe pathologique de l’étude ne sert pas au contrôle.
- [PMID 7588971](https://pubmed.ncbi.nlm.nih.gov/7588971/) : pilote distinct, 20 nouveau-nés à terme sans pathologie cardiaque, pulmonaire ou rénale selon ses critères ; flux interatrial majoritairement gauche vers droite au premier jour chez 11 participants. Les fenêtres et méthodes ne sont pas interchangeables et cette comparaison ne fournit pas un débit volumique ni des temps de fermeture anatomique.

**Preuve candidate** : comparer le côté d’origine, la phase et la détection selon la fenêtre observée, avant de chercher un modèle quantitatif. Ne pas utiliser ces observations postnatales comme mesures prénatales, ni comme tolérances universelles. Aucune série individuelle ni licence de données vérifiée. Aucune modification du moteur, aucun profil qualifié. Total : 111 liaisons et 28 preuves candidates.

## 34. Placenta : deux circulations, une frontière d’échange (AGE-00)

[Registre C0419–C0423](P01_REGISTRE_J0_INTERFACE_PLACENTAIRE.tsv), contrôlé dans la Terminologia Embryologica, deuxième édition : [partie IV, pp. 249–251](https://ifaa.unifr.ch/Public/EntryPage/THE/FIPAT-TE2-Part4.pdf#page=60). Les références 7742, 7775, 7782 et 7793–7795 ancrent l’organe, les villosités terminales, le réseau fœtal, l’espace intervilleux et la frontière. Les deux repères de la frontière sont groupés pour le suivi, sans en déclarer l’équivalence terminologique. Les références aux composants tissulaires ne sont pas des réservoirs sanguins. Aucun de ces cinq objets n’est implémenté ou qualifié par cette lecture.

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0112 | C0283 → C0422 → C0369  ; la plaque chorionique et ses branches TE2:7753–7756 sont des repères topologiques, pas de nouveaux volumes décidés. | G15 / L06 | Le trajet sanguin fœtal reste dans son circuit ; C0283 et C0369 sont les repères ombilicaux déjà présents, sans créer de seconde entrée. Ne pas transformer le reliquat de K0098 en voie de retour postnatale. |
| K0113 | Compartiment maternel C0420 ↔ frontière C0423 ↔ compartiment fœtal C0422  | G15 / L06 | Pour une substance donnée, séparer quantité transférée, stock et consommation éventuelle du tissu, sans fusionner les deux débits sanguins. Ne pas déduire un coefficient de transfert ni un sens universel de la nomenclature. |

La frontière n’est pas assimilable à C0049 (air–sang), dont le compartiment et les mécanismes diffèrent. Aucune source in vivo n’est qualifiée ici pour vérifier les flux ou leur évolution avec l’âge gestationnel. La preuve attendue devra séparer mesures de perfusion, mesures de transfert et limites du protocole. Inventaire TE2 limité à ces repères : ni la placentation complète ni les trajectoires maternelles ne sont closes. Total : **423 fiches** (89 distinctes, 198 agrégées, 136 reportées), **113 liaisons** et **28 preuves candidates**. Aucun code modifié.

### V0029 · Placenta à terme ou en fin de grossesse : perfusion et bilan d’oxygène

**Preuve candidate**, AGE-00 / G15 / L06 pour K0112 et K0113. Elle distingue trois observations qui n’ont pas la même résolution et ne doivent pas être fusionnées.

| Source primaire | Observables | Contrôle autorisé par le protocole et limite |
|---|---|---|
| [PMID 33675040, IRM du bilan utéroplacentaire et fœtal](https://pubmed.ncbi.nlm.nih.gov/33675040/) | Bras humain : 20 grossesses uniques en fin de gestation (36 ± 2 semaines). Débits dans les principaux vaisseaux utérins et ombilicaux par contraste de phase ; contenu en oxygène estimé à partir de la relaxométrie. Apport et consommation d’oxygène calculés. | Candidat principal pour comparer séparément les bilans globaux. Le bilan utéroplacentaire n’isole pas la consommation du placenta seul et ne mesure pas un flux intravillositaire. Ne pas traiter les mesures ovines de l’étude comme humaines ni le stade observé comme une trajectoire de grossesse. |
| [Dellschaft et al., 2020, hémodynamique placentaire in vivo](https://doi.org/10.1371/journal.pbio.3000676) | Dans le groupe de grossesses saines, IRM sensible au mouvement du sang et à son oxygénation apparente ; distingue notamment le mouvement global des mouvements incohérents à une autre échelle. | Comparer des tendances régionales avec la même technique, pas un débit de vaisseau ni une concentration déduits d’un seul voxel. Article ouvert mais données individuelles soumises à conditions d’accès. |
| [Soydemir et al., 2011, perfusion d’un lobule isolé](https://pubmed.ncbi.nlm.nih.gov/20921952/) | Deux circuits expérimentaux séparés ; pour la condition dite normoxique, cinq lobules et plusieurs lectures d’O₂ dissous dans la sortie veineuse fœtale en régime quasi stationnaire. | Comparateur de banc à conditions contrôlées seulement. Les lectures ne sont pas autant de sujets ; une tension d’oxygène dissous n’est pas un contenu total du sang. La condition expérimentale comparée à la prééclampsie ne sert pas au profil sain. |

**Contrôle proposé** : vérifier d’abord le bilan à partir des entrées/sorties vasculaires, en conservant côté maternel/fœtal, unité, méthode d’estimation et périmètre du stock. Traiter séparément la perfusion régionale et l’oxygénation apparente. Ne pas transformer les trois protocoles en une mesure directe du transfert à la membrane, ni leur emprunter des seuils. Données individuelles et droits de réutilisation non vérifiés ; aucune demande ni importation. Total : **29 preuves candidates**, aucun profil qualifié.

## 35. Phosphate : sang, rein et signal régulateur, séparément du calcium

[Registre C0424–C0426](P01_REGISTRE_J0_BILAN_PHOSPHATE.tsv). Le phosphate circulant et la quantité recueillie dans l’urine ne sont pas un même observable. C0426 désigne le signal circulant FGF23 intact ; le résultat d’un dosage C-terminal reste distinct. On réutilise le rein C0071 et le plasma C0054, sans importer une loi de K0106–K0108 propre au calcium.

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0114 | Phosphate circulant C0424 → rein C0071 → phosphate urinaire C0425 ; signal C0426 à examiner séparément | G03 / G11 | Distinguer concentration sérique/plasmatique, quantité excrétée sur une fenêtre et indices de réabsorption. Enregistrer l’intact et le C-terminal séparément ; aucune relation causale chiffrée n’est attribuée par ce rapprochement. |

### V0030 · Références de phosphate : différence d’âge ou réponse à un apport

- [HARP, PMID 37850343](https://pubmed.ncbi.nlm.nih.gov/37850343/) : étude transversale monocentrique, 455 enfants d’environ 0,1 à 18 ans. Percentiles par âge pour la concentration, des indices rénaux et le FGF23 intact. Le rapport phosphate/créatinine dans l’urine n’est pas une excrétion en quantité sur 24 h. Ces données ne suivent pas un même enfant et ne couvrent pas les premières heures de vie.
- [Scotti Gerber et al., PMID 39601886](https://pubmed.ncbi.nlm.nih.gov/39601886/) : dix jeunes hommes en bonne santé, deux périodes de cinq jours en essai croisé randomisé ; régime standardisé complété par un chélateur ou des capsules selon le protocole. Les concentrations plasmatiques, l’excrétion de 24 h et le FGF23 intact changent au contraste étudié, pas nécessairement les autres dosages. Le protocole ne constitue ni une plage d’âge ni une preuve que le FGF23 explique à lui seul l’écart d’excrétion.

- [Schermuly et al., HARA, PMID 42338688](https://pubmed.ncbi.nlm.nih.gov/42338688/) : 504 adultes de 18 à 70 ans. La cohorte documente phosphate sérique, FGF23 intact et total, Klotho soluble et indices de réabsorption rénale. C’est une comparaison basale par âge et sexe, pas une intervention ni un prélèvement systématiquement à jeun. Ne pas assimiler total, C-terminal et intact sans vérifier la technique. L’article est sous CC BY 4.0 ; certaines données ne sont pas publiques et peuvent être demandées aux auteurs, ce qui n’a pas été fait.
- Contrôles externes **du phosphate circulant seulement** : [CALIPER, PMID 31445880](https://pubmed.ncbi.nlm.nih.gov/31445880/) en pédiatrie, séparément de HARP ; [Bosman et al., PMID 39283962](https://pubmed.ncbi.nlm.nih.gov/39283962/) dans la Rotterdam Study et UK Biobank, dès 40 ans, sans insuffisance rénale chronique dans la population analysée. Ces sources ne fournissent pas, dans ce rapprochement, une validation indépendante des indices rénaux ou du FGF23. Ne pas réunir leurs courbes et ne pas extrapoler HARA à 80 ans.

**Preuve candidate** : comparer le profil basal par âge et la réponse adulte à un apport dans deux contrôles différents. Maintenir distincts matrices sanguines, fenêtres et unités urinaires. Ni l’absorption intestinale nette, ni le stock osseux de phosphate, ni l’intégralité de la boucle vitamine D–PTH–FGF23 ne sont vérifiés ici. Données individuelles et droits non vérifiés ; aucune demande ni importation. Total : **426 fiches** (89 distinctes, 198 agrégées, 139 reportées), **114 liaisons** et **30 preuves candidates**. Aucun profil qualifié ni code modifié.

## 36. Perfusion utéroplacentaire : garder la branche maternelle séparée

[Registre C0427–C0430](P01_REGISTRE_J0_PERFUSION_MATERNELLE.tsv). Ancrages : [TA2 partie IV](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-4.pdf), positions 4330–4331 (artère et branches), 5046–5047 (veines et plexus) ; [TE2 partie IV, page imprimée 251](https://ifaa.unifr.ch/Public/EntryPage/THE/FIPAT-TE2-Part4.pdf#page=62), position 7807 (repère spiralé). Le rapprochement TA2–TE2 ne présume pas que toutes les branches utérines sont des arrivées placentaires. Il précise le raccord jusque-là reporté dans l’[audit TE2](P01_AUDIT_TE2_PLACENTA_CORDON_7742_7809.tsv), lequel conserve son état à l’instantané d’origine.

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0115 | Axe iliaque interne maternel C0281 → artère utérine C0427 → arrivée spiralée C0428 → espace intervilleux C0420 | G15 / L06 | Définir où se mesure l’entrée. Un débit utérin en amont ne vaut pas mesure du débit d’une branche spiralée ou du débit placentaire seul. Ne pas imposer une anatomie de branche universelle. |
| K0116 | Espace C0420 → retour utérin C0429 → iliaque interne veineuse C0360 ; C0430 repère le drainage sans en imposer le trajet unique | G15 / L06 | Garder distincts drainage maternel et retour ombilical C0369. Le plexus ne crée pas un volume ou un débit ajouté au collecteur en l’absence de preuve. |

[Les observations in vivo de Dellschaft et al.](https://doi.org/10.1371/journal.pbio.3000676), déjà classées en V0029, suggèrent des différences régionales entre mouvements d’entrée et drainage ; elles ne donnent pas ici le débit de chaque branche ni un calendrier de maturation normal. Pour un bilan de l’espace C0420, traiter séparément entrée, sortie, variation de stock et transfert de substance K0113. Ne pas soustraire la perfusion fœtale K0112 du débit maternel. Aucun couplage implémenté ou qualifié. Total : **430 fiches** (89 distinctes, 198 agrégées, 143 reportées), **116 liaisons** et **30 preuves candidates**.

## 37. Retour ombilical : bifurcation hépatique et canal veineux

[Registre C0431–C0432](P01_REGISTRE_J0_TRANSITION_VEINEUSE.tsv), fondé sur les positions 5143 et 5144 de la [TE2 partie III](https://ifaa.unifr.ch/Public/EntryPage/THE/FIPAT-TE2-Part3.pdf#page=47). Le canal fœtal C0431 se distingue du ligament veineux C0432. Ce dernier ne remplace ni la veine ombilicale C0369 ni son repère ligamentaire rond C0370. Le raccord précise K0098 sans modifier les trajets porte et hépatique de référence chez l’adulte.

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0117 | C0369 → soit dérivation C0431 vers le retour cave C0028, soit branche hépatique prénatale rattachée à C0141 ; G05 ne reçoit pas pour autant une nouvelle branche de K0025 | G01 / G15 / L06 | Comparer les parts avec le même débit ombilical dénominateur, sans compter la dérivation comme une deuxième arrivée du placenta. Ne pas assimiler la part ombilicale qui passe par le foie à tout son débit. C0432 reste un repère, pas un trajet perfusé. |

### V0031 · Répartition du débit ombilical selon le stade de gestation (AGE-00)

- [Kiserud et al., PMID 10649170](https://pubmed.ncbi.nlm.nih.gov/10649170/) : étude transversale de 197 grossesses à faible risque, de 18 à 41 semaines, avec mesures échographiques du débit ombilical et du canal veineux. La part dérivée est plus faible aux stades tardifs dans les agrégats. Les percentiles séparent les observations et ne constituent pas le suivi d’un fœtus.
- [Bellotti et al., PMID 10993792](https://pubmed.ncbi.nlm.nih.gov/10993792/) : autre étude, 137 fœtus de 20 à 38 semaines, débits étudiés au Doppler couleur, avec évaluation hépatique. Le débit absolu du canal peut croître alors que sa part dans le débit ombilical et son débit rapporté au poids diminuent. Ne pas comparer ces trois mesures comme un seul observable.

**Preuve candidate** : comparer aux stades effectivement observés, dans chaque étude, le débit absolu, la normalisation par masse et la fraction du débit ombilical. Ne pas transformer les deux cohortes en une courbe normative commune ; elles ne vérifient ni le premier trimestre, ni le délai de fermeture postnatale, ni le transport d’oxygène jusqu’à l’oreillette. Aucune série individuelle ni licence de données vérifiée. Total : **432 fiches** (89 distinctes, 198 agrégées, 145 reportées), **117 liaisons** et **31 preuves candidates**. Aucun profil qualifié ni code modifié.

### V0032 · Après la naissance : perméabilité du canal veineux et arrêt du retour placentaire

**Preuve candidate**, AGE-01 / G01–G15 / L06. K0117 est une répartition *prénatale*. Une fois le retour ombilical interrompu, un signal dans C0431 ne démontre ni une perfusion placentaire ni la conservation de la fraction ombilicale de V0031. La frontière observée dans la seconde étude est portocave : distinguer ce passage résiduel du trajet prénatal et de son repère ligamentaire C0432.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Fugelseth et al., PMID 9377136](https://pubmed.ncbi.nlm.nih.gov/9377136/) | 50 nouveau-nés en bonne santé, tous à terme, étudiés de J1 à J18. L’échographie a observé séparément le canal veineux, le canal artériel et le passage interatrial. À J1, un signal de vitesse inverse dans le canal veineux est signalé chez 10 enfants. | Comparer la persistance du signal propre à chaque liaison, sans appliquer au canal veineux l’état de K0065 ou K0111. Le signe d’une vitesse n’est pas à lui seul un bilan de débit net. |
| [Loberant et al., PMID 1414780](https://pubmed.ncbi.nlm.nih.gov/1414780/) | 73 nouveau-nés à terme examinés à J1–J2, avec échographie et Doppler. La publication décrit le trajet depuis le côté gauche du réseau porte vers la veine cave inférieure ; à J6–J7, 41 des 60 réexaminés présentent encore un signal de passage. | Préserver le dénominateur par visite, distinguer non réexaminé et absence de signal, et comparer par fenêtres plutôt qu’à une heure exacte. Le Doppler ne date pas la transformation en ligament. |

Ne pas fusionner les deux proportions ni transformer le dernier examen positif en instant de fermeture. Les protocoles ne vérifient ni les premières minutes, ni les prématurés, ni le débit volumique de passage portocave. Aucun accès aux enregistrements individuels ou droit de réutilisation vérifié ; aucune donnée importée. Total : **432 fiches**, **117 liaisons** et **32 preuves candidates**. Aucun profil qualifié ni code modifié.

## 38. Bilan amniotique : une contribution rénale, pas le bilan complet

[Registre C0433–C0434](P01_REGISTRE_J0_BILAN_AMNIOTIQUE.tsv) : [TE2 partie IV](https://ifaa.unifr.ch/Public/EntryPage/THE/FIPAT-TE2-Part4.pdf), positions 7640 et 7641. La cavité et son contenu ont deux repères, mais le volume de liquide n’est compté qu’une fois. L’amnios TE2:7738 désigne une membrane et non ce volume. La fiche du rein reste générique : ce chemin ne lui attribue pas une loi de filtration adulte.

| Liaison | Participants | Groupe | Contrôle attendu |
|---|---|---|---|
| K0118 | Rein fœtal C0071, contribution de C0120, stockage vésical C0085 → urètre C0086 → liquide C0434 dans C0433 | G03 / G15 / L06 | Distinguer accumulation dans la vessie, vidange par épisodes et variation du stock amniotique. Un débit estimé durant le remplissage n’est ni le débit de chaque vidange, ni la variation du stock total. |

### V0033 · Remplissage vésical fœtal et âge gestationnel

- [Touboul et al., PMID 18295175](https://pubmed.ncbi.nlm.nih.gov/18295175/) : 167 grossesses uniques sans anomalie du volume amniotique recensée dans le protocole, 20–41 semaines. L’échographie 3D fournit au moins trois estimations de volume pendant le remplissage, puis une régression estime la production horaire.
- [Lee et al., PMID 17628483](https://pubmed.ncbi.nlm.nih.gov/17628483/) : 154 grossesses uniques non compliquées, 24–40 semaines, mesures 3D vésicales répétées à courte échéance ; protocole transversal. La mesure est une estimation à partir de la vessie, pas du liquide amniotique. Les estimations près du terme divergent entre études ; ne pas assimiler points résumés, méthodes d’ajustement ou populations.

**Contrôle proposé** : comparer le remplissage sur des fenêtres analogues, conserver les unités et les stades, puis documenter séparément les volumes de vidange et le bilan amniotique global. La déglutition, les contributions pulmonaires et les échanges membranaires ne sont pas quantifiés dans ces contrôles ; éviter de déduire le volume global en intégrant seulement K0118. Aucun accès aux séries individuelles ni droit de réutilisation vérifié, aucune donnée importée. Total : **434 fiches** (89 distinctes, 198 agrégées, 147 reportées), **118 liaisons** et **33 preuves candidates**. Aucun profil qualifié ni code modifié.

### V0034 · Volume amniotique : mesure de stock, indices et délai entre observations

**Preuve candidate**, AGE-00 / G15 / L06 pour le stock C0434, complémentaire de K0118/V0033. Cette fiche ne qualifie aucun flux entrant ou sortant du compartiment.

| Source primaire | Observables et périmètre | Contrôle indépendant proposé |
|---|---|---|
| [PMID 9380309, volume dans les grossesses uniques](https://pubmed.ncbi.nlm.nih.gov/9380309/) | 144 grossesses uniques classées normales par l’étude, de 15 à 40 semaines, dans une population recrutée à l’occasion d’une indication d’amniocentèse. Volume estimé par dilution d’un traceur ; tendance selon l’âge par régression. | Comparer un volume (mL), avec la dispersion et les fenêtres de l’étude. La courbe ajustée n’est pas une trajectoire suivie chez un même fœtus et la sélection n’est pas un échantillonnage général de la population. |
| [Dildy et al., PMID 1415438](https://pubmed.ncbi.nlm.nih.gov/1415438/) | Comparaison de techniques échographiques avec la dilution chez 50 participantes au troisième trimestre. Les auteurs décrivent des écarts dont le sens diffère selon le volume. | Une mesure de profondeur ou un indice en cm ne se valide ni ne se convertit en mL par défaut. Cette série compare des méthodes, pas le bilan de production et de consommation. |
| [Magann et al., PMID 12380671](https://pubmed.ncbi.nlm.nih.gov/12380671/) | 15 grossesses uniques avec membranes intactes, estimation par dilution comparée au recueil lors de l’accouchement. Concordance plus étroite dans le petit sous-groupe aux mesures rapprochées que dans celui aux mesures espacées. | Documenter le délai entre observations ; l’écart d’une paire non contemporaine ne représente pas uniquement une erreur d’instrument. Ni les proportions ni les délais ne deviennent des seuils logiciels. |

Le contrôle du stock doit rester distinct du contrôle de la production horaire V0033 ; ne pas soustraire la pente d’une courbe agrégée à un débit relevé dans une autre cohorte pour en déduire la déglutition ou un transfert membranaire. Données individuelles et droits non vérifiés ; aucune demande ni importation. Total : **434 fiches**, **118 liaisons** et **34 preuves candidates**. Aucun profil qualifié ni code modifié.

## 39. V0035 · Premières respirations : aération et répartition de l’air, pas perfusion

**Preuve candidate**, AGE-01 / G01–G02 ; K0003 et K0009 pour les grandeurs respiratoires, pas K0004 pour le transfert vers le sang. La comparaison complète V0024, qui observe saturation préductale et fréquence, sans attribuer ces observations aux mêmes enfants.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Gaertner et al., 2026](https://doi.org/10.1093/ajrccm/aamag008) | 46 nouveau-nés à terme après voie basse. Tomographie d’impédance électrique : 10 premières respirations puis fenêtres à chaque minute jusqu’à 10 min. Le signal de fin d’expiration sert de marqueur d’aération et la dixième respiration de référence d’analyse. Positions couchées différentes avant et après environ une minute. | Comparer les variations et la répartition à travers la même fenêtre. Les unités d’impédance normalisées par la masse ne sont pas un volume mesuré en mL ; ne pas isoler un effet du temps si la posture change aussi. |
| [Tingay et al., 2021](https://pubmed.ncbi.nlm.nih.gov/33545023/) | 17 nouveau-nés à terme, césarienne programmée sans réanimation, 1 401 respirations retenues jusqu’à 6 min. Même famille de mesure, avec vidéo pour distinguer cri et respiration courante ; l’étude rapporte l’obtention d’un niveau stable de capacité résiduelle fonctionnelle selon son propre critère. | Comparateur de séquences et de répartition ; ne pas comparer sans précaution la montée initiale d’un marqueur à son critère de stabilisation. La différence de voie de naissance entre études ne prouve pas un effet causal ; certains coauteurs sont communs et ce n’est pas une réplication avec une méthode différente. |

Aucun des deux protocoles ne mesure directement un débit cardiaque ou le transfert local d’oxygène à l’interface C0049. Le recrutement d’air n’est pas la clairance liquidienne mesurée directement ; les deux observations doivent rester séparées. Données individuelles de Gaertner soumises à proposition et accord d’accès ; aucune demande ni importation. Total : **434 fiches**, **118 liaisons** et **35 preuves candidates**. Aucun profil qualifié ni code modifié.

### V0036 · Première inspiration : pression, volume inspiré et volume retenu (AGE-01)

**Preuve candidate**, G02 / K0009. Complète V0035 par des observables mécaniques, pas par conversion des valeurs d’impédance en mL. Séparer pression (et site de mesure), volume inspiré durant le cycle et volume retenu après expiration.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Vyas et al., PMID 3763256](https://pubmed.ncbi.nlm.nih.gov/3763256/) | Nouveau-nés à terme par voie basse. Pressions œsophagienne et gastrique et variations de volume à la bouche mesurées simultanément au début de la respiration spontanée. Le volume de la première inspiration est associé à la capacité résiduelle de fin du premier cycle ; le pic de pression seul ne présentait pas cette association dans cette étude. | Comparer les grandeurs sur le même cycle. L’indice pression–temps décrit n’est ni le pic de pression, ni une force du diaphragme, ni un mécanisme causal démontré. Effectif et séries individuelles non établis par le résumé utilisé. |
| [Mortola et al., PMID 7068487](https://pubmed.ncbi.nlm.nih.gov/7068487/) | 20 nouveau-nés en bonne santé après césarienne. Description du volume courant, de la rétention d’air après la première expiration et des interruptions expiratoires ; mesure supplémentaire vers 60 minutes chez huit d’entre eux. | Contraste temporel distinct ; ne pas assimiler 20 enfants à 20 observations à 60 min, ni la capacité résiduelle du premier cycle à son niveau stabilisé. Ce protocole ne constitue pas un essai d’effet de la voie de naissance par rapport à Vyas. |

**Règle de contrôle** : un changement de volume à la bouche n’est pas à lui seul une mesure de la pression locale ni du transfert alvéolo-capillaire. Ne pas imposer de pression d’ouverture universelle ni dériver une loi adulte de ces premières respirations. Les mesures mécaniques anciennes et les cartes d’impédance récentes peuvent éclairer des observables différentes ; ne pas créer un enregistrement synchrone en les fusionnant. Données individuelles et droits non vérifiés, aucune demande ni importation. Total : **434 fiches**, **118 liaisons** et **36 preuves candidates**. Aucun profil qualifié ni code modifié.

## 40. V0037 · Croissance alvéolaire après la naissance

**Preuve candidate**, G01 / C0045 (unité alvéolaire), à distinguer de K0003 (arrivée de l’air) et K0004 (transfert vers le sang). Les premiers cycles respiratoires de V0035–V0036 renseignent l’aération en minutes ; ils ne renseignent pas la formation d’alvéoles sur plusieurs années.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Narayanan et al., PMID 22071328](https://pubmed.ncbi.nlm.nih.gov/22071328/) | 109 sujets sains de 7 à 21 ans. Volumes pulmonaires par spirométrie et pléthysmographie ; IRM hélium-3 : diffusion apparente à la capacité résiduelle fonctionnelle chez 109, seconde mesure de distance de diffusion chez 46. | Comparer les dimensions des espaces aériens au volume pulmonaire dans les conditions de l’étude. Le nombre d’alvéoles est inféré en confrontant les observations à un modèle de simple expansion, pas compté sur l’image. Ce contraste transversal ne fournit pas une trajectoire individuelle. |
| [Herring et al., PMID 24907055](https://pubmed.ncbi.nlm.nih.gov/24907055/) | Poumons humains post-mortem. Estimation stéréologique du nombre d’alvéoles à partir d’échantillons du tissu ; le résumé décrit une plage de 2 mois à 15 ans. | Comparateur anatomique indépendant de l’IRM, compatible avec une augmentation du nombre au-delà de la petite enfance. Ne pas traiter une estimation sur tissu préparé comme un volume respiré chez le vivant, ni ajuster une courbe normative à partir de cette seule série. |

**Règle de contrôle** : distinguer nombre d’unités, taille des espaces aériens, volume à la fin d’une expiration calme et débit ventilatoire. Les deux études permettent une comparaison qualitative dans leurs âges qui se recouvrent, pas une conversion entre méthodes ni une validation des flux d’O₂. Ne pas extrapoler aux premières heures de vie, à un âge exact de fin de croissance ou au vieillissement. Données individuelles et droits non vérifiés ; aucune demande ni importation. Total : **434 fiches**, **118 liaisons** et **37 preuves candidates**. Aucun profil qualifié ni code modifié.

### V0038 · Volume de fin d’expiration après la transition néonatale

**Preuve candidate**, G02 / K0009, AGE-02 à AGE-05 pour les comparaisons pédiatriques ; ne valide ni le nombre d’alvéoles (V0037) ni les échanges sanguins (K0004). La capacité résiduelle fonctionnelle (CRF) désigne le volume gazeux qui reste en fin d’expiration calme, pas le volume déplacé à chaque respiration.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [PMID 7644774](https://pubmed.ncbi.nlm.nih.gov/7644774/) | 24 nouveau-nés à terme, mesurés entre 1 et 5 jours : CRF par dilution d’hélium ; volume gazeux thoracique et résistance des voies aériennes par pléthysmographie. | Comparer les modalités chez le même nouveau-né. Ce n’est ni le premier cycle respiratoire, ni une série qui suit chaque naissance jusqu’au cinquième jour. |
| [Gappa et al., PMID 8256890](https://pubmed.ncbi.nlm.nih.gov/8256890/) | Mesures appariées chez 11 nourrissons sains de 2 à 18 mois, par lavage de l’azote et pléthysmographie. Écart moyen en faveur de la pléthysmographie, avec dispersion des écarts individuels. | Une différence entre instruments chez le même enfant n’est pas une évolution avec l’âge. Ne pas convertir la dilution d’hélium de l’autre étude en lavage de l’azote, ni appliquer une correction moyenne à tous les profils. |
| [Global Lung Function Initiative, PMID 39326920](https://pubmed.ncbi.nlm.nih.gov/39326920/) | Équations issues de 1 579 observations uniques retenues de 2 à 81 ans par lavage sur plusieurs respirations, distinctes pour le volume de fin d’expiration et l’indice de clairance pulmonaire. Pour la CRF, les équations par sexe intègrent l’âge et la taille. | Comparateur pour la modalité documentée à partir de 2 ans. Ne fournit ni mesure avant 2 ans, ni suivi de maturation par individu, ni équivalence avec la pléthysmographie. La borne globale de 81 ans ne qualifie pas un profil octogénaire. |

**Règle de contrôle** : rattacher toute valeur à sa méthode, au contexte respiratoire, à l’âge et, si disponibles, à la posture et à la taille. Ne pas concaténer ces cohortes pour obtenir une courbe des premiers jours à l’âge adulte ; aucune continuité entre les fenêtres n’est démontrée ici. Pas de seuil logiciel, de données individuelles importées ou de profil qualifié. Total : **434 fiches**, **118 liaisons** et **38 preuves candidates**. Aucun code modifié.

## 41. V0039 · Déglutition fœtale : événement visible et volume ingéré distincts

**Preuve candidate**, AGE-00 / G15 / L06. Le trajet depuis le liquide C0434 dans la cavité C0433 vers l’oropharynx puis l’œsophage mérite un contrôle indépendant de l’apport urinaire K0118. C’est une proposition de rapprochement pour J0, pas une nouvelle liaison K ni un débit de sortie validé.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Petrikovsky et al., PMID 7675388](https://pubmed.ncbi.nlm.nih.gov/7675388/) | Dix fœtus entre 36 et 41 semaines, échographie sagittale avec Doppler couleur : mouvements de succion, bolus oral et orientation du liquide par rapport aux structures. Des passages vers le nasopharynx et la trachée sont aussi observés. | Décrire la séquence et les destinations visibles sans compter tout mouvement de liquide dans la bouche comme un passage œsophagien. Pas de volume net par événement établi ici. |
| [Levy et al., PMID 16161177](https://pubmed.ncbi.nlm.nih.gov/16161177/) | 80 fœtus normaux, de 30 à 38 semaines, observés pendant 15 minutes. Comptages échographiques de déglutitions et de mouvements de succion, comparés entre observateurs. | Candidat pour la reproductibilité du comptage sur la fenêtre d’observation, non pour le volume avalé ou la fréquence sur une journée entière. |
| [Zieliński et al., PMID 30010180](https://pubmed.ncbi.nlm.nih.gov/30010180/) | 46 grossesses uniques sans anomalie fœtale décrite. Doppler des vitesses maximales nasales ; événements de déglutition identifiés vers l’œsophage et régurgitations vers l’extérieur consignées séparément. | Contraste indépendant pour le sens du trajet. Une vitesse maximale nasale ne donne pas un débit œsophagien ; la séparation des cohortes à 27 semaines n’est pas une transition universelle. |

**Règle de contrôle** : distinguer succion, entrée orale, passage œsophagien et retour oral. Ne pas multiplier une fréquence observée par un volume supposé, transformer une vitesse locale en débit total, ni soustraire les données de V0033 et V0034 pour estimer ce qui manque. Le débit net ingéré, la contribution pulmonaire et les échanges membranaires restent ouverts ; aucune série individuelle importée, aucun profil qualifié. Total : **434 fiches**, **118 liaisons** et **39 preuves candidates**. Aucun code modifié.

### Raccord K0119 · Passage fœtal vers l’œsophage

[Registre C0435–C0436](P01_REGISTRE_J0_TRANSIT_PHARYNGO_OESOPHAGIEN.tsv), [TA2 partie III, chapitre 5](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-3.pdf#page=5), positions 2875 et 2887. Ces fiches reportées remplacent le report non rattaché de ces deux positions pour ce contrôle uniquement ; l’audit d’origine reste un instantané. Le repère buccal TA2 2774 reste documentaire, sans déduire une capacité buccale ni confondre l’entrée, les parois et le contenu. L’oropharynx n’est ni le larynx C0034 ni tout le pharynx. L’œsophage est en amont de l’estomac C0124 : le trajet post-gastrique K0022 n’est pas modifié.

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0119 | Contenu C0434 dans C0433 → entrée buccale (TA2 2774) → région C0435 → passage vers C0436 | G05 / G15 / L06 | AGE-00 uniquement pour ce trajet. Ne pas compter la succion, la régurgitation ni une direction nasale ou trachéale comme ingestion nette. V0039 documente des événements et des directions, sans quantifier le flux net ; destination gastrique et absorption ne sont pas démontrées par ce raccord. |

Le lien est **proposé**. Le contrôle ultérieur doit identifier la destination et le sens sur la même séquence avant d’envisager une mesure de volume. Total : **436 fiches** (89 distinctes, 198 agrégées, 149 reportées), **119 liaisons** et **39 preuves candidates**. Aucun statut logiciel modifié, aucun code ajouté.

## 42. V0040 · Mouvements respiratoires fœtaux et déplacement de liquide

**Preuve candidate**, AGE-00 / G02–G15 / L06. Cette observation concerne les mouvements et le liquide dans les voies respiratoires fœtales, pas l’aération postnatale de V0035–V0036 ni la déglutition de K0119. Les repères C0033 (nasal) et C0035 (trachéal) ne désignent pas un même point de mesure.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [PMID 10701851](https://pubmed.ncbi.nlm.nih.gov/10701851/) | 47 fœtus sans anomalie rapportée, de 20 à 39 semaines. Doppler couleur pour repérer le mouvement trachéal puis Doppler spectral pour suivre la vitesse sur des cycles successifs. Les auteurs décrivent des épisodes réguliers ou irréguliers. | Comparer la forme et le sens des vitesses sur le cycle et identifier les épisodes sélectionnés. Les cycles répétés d’un fœtus ne sont pas autant de sujets indépendants ; ils ne renseignent pas la production nette de liquide pulmonaire. |
| [Cosmi et al., PMID 12628530](https://pubmed.ncbi.nlm.nih.gov/12628530/) | Étude transversale de 1 882 grossesses sans complication rapportée, de 14 à 40 semaines : mouvements abdominal et thoracique au mode M, vitesses liquidiennes nasales au Doppler. | Séparer déplacement de la paroi et mouvement du liquide ; l’absence de signal lors d’une observation ne prouve pas l’absence du mécanisme. Les âges de détection ne sont pas des seuils biologiques ni des dates à coder. |
| [PMID 9168577](https://pubmed.ncbi.nlm.nih.gov/9168577/) | Comparaison préliminaire des vitesses nasales et trachéales pendant un même épisode. Le volume déplacé dans la trachée par cycle est calculé ; l’intégrale de vitesse et les pics sont des indicateurs distincts. | Ne pas substituer la vitesse nasale à la vitesse trachéale, ou l’un des pics au bilan signé du cycle. Un volume oscillant par cycle n’est pas une sécrétion nette vers la cavité amniotique. |

**Règle de contrôle** : identifier le site, la phase du mouvement et les unités avant comparaison. Ne pas utiliser ces séries pour inférer une mesure du transport à travers l’épithélium, le renouvellement du liquide ou un débit continu vers C0434. Aucun débit de sécrétion ou de résorption n’est qualifié ici ; pas de rapprochement avec un débit sanguin ou une ventilation à l’air. Total : **436 fiches**, **119 liaisons** et **40 preuves candidates**. Aucun code modifié.

### Raccord K0120 · Déplacement liquidien respiratoire prénatal

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0120 | Mouvement thoraco-abdominal (diaphragme C0059 comme repère anatomique) ↔ déplacement liquidien local observé à C0035 ; C0033 est un autre site d’observation | G02 / G15 / L06 | AGE-00. V0040 documente des vitesses et des mouvements ; le couplage n’impose ni force musculaire ni synchronisation universelle. C0034 délimite un passage anatomique, sans ouverture ou fermeture déduite des seules vitesses. |

K0120 ne remplace ni K0009 pour la mécanique ventilatoire de référence, ni K0119 pour le passage vers l’œsophage. Déclarer séparément les phases et le sens des vitesses au site observé. Un mouvement aller-retour ne prouve pas une sortie nette vers C0434 ; aucune source ou perte n’est ajoutée au bilan amniotique. Ne pas identifier la phase fœtale à une inspiration d’air et ne pas projeter ces séries sur les premières respirations de V0035–V0036.

Lien **proposé**. Aucun compartiment supplémentaire ni décision approuvée. Total : **436 fiches**, **120 liaisons** et **40 preuves candidates**. Aucun code modifié.

## 43. V0041 · Passage d’eau à travers l’amnios : preuve sur tissu et limite in vivo

**Preuve candidate**, AGE-00 / G15 / L06 pour le bilan de C0434 dans C0433. L’amnios (TE2 7738) est une membrane, pas le stock amniotique. Ne pas le confondre avec l’interface d’échange entre circulations maternelle et fœtale C0423/K0113.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Porta et al., PMID 2930789](https://pubmed.ncbi.nlm.nih.gov/2930789/) | Amnios humain monté entre deux chambres après l’accouchement ; mouvement net d’eau relevé sous gradients hydrostatique et osmotique appliqués séparément. | Le passage est mesuré **sur tissu**, sous conditions expérimentales connues. Comparer les modalités séparément ; les coefficients ne sont pas un volume quotidien transféré pendant la grossesse. |
| [PMID 2804455](https://pubmed.ncbi.nlm.nih.gov/2804455/) | Membranes fœtales humaines à terme étudiées en chambres : mesures électriques et diffusion de l’eau et de l’urée ; amnios et chorion comparés. | Distinguer amnios, chorion, diffusion d’un soluté et mouvement net d’eau. L’amniochorion étudié n’est pas à lui seul un trajet complet jusqu’aux circulations. |
| [PMID 12388974](https://pubmed.ncbi.nlm.nih.gov/12388974/) | Prélèvements à 37–40 semaines après césarienne programmée avant travail : comparaison du site recouvrant le placenta et des membranes réfléchies, par mesures d’expression et de localisation des aquaporines. | Le site de prélèvement est nécessaire au rapprochement anatomique. Une expression cellulaire ne mesure ni débit ni sens du passage in vivo. Ne pas supposer que les deux sites sont interchangeables. |

**Règle de contrôle** : marquer séparément région, couches traversées, gradient et observable. L’existence d’un mouvement d’eau à travers un prélèvement ne suffit pas à fixer le gradient, la surface fonctionnelle ou le devenir de l’eau dans l’organisme. Le bilan in vivo reste non quantifié ; ne pas le déduire par différence avec V0033–V0034 et ne pas importer de coefficient animal. Aucune nouvelle liaison K, aucun code modifié. Total : **436 fiches**, **120 liaisons** et **41 preuves candidates**.

### Raccord K0121 · Frontière amniotique selon la région

[Registre C0437–C0440](P01_REGISTRE_J0_MEMBRANES_FOETALES.tsv), [TE2 partie IV, page imprimée 249](https://ifaa.unifr.ch/Public/EntryPage/THE/FIPAT-TE2-Part4.pdf#page=60), positions 7738–7741. Ce raccord précise les reports de l’[audit 7677–7741](P01_AUDIT_TE2_ANNEXES_PRECOCES_7677_7741.tsv) sans changer son instantané ni compter ces positions une seconde fois. L’amnios sous rubrique du cordon (7744) ne fournit pas un trajet membranaire supplémentaire dans ce contrôle. C0439 désigne l’ensemble des membranes associées, pas une couche ou un volume supplémentaire à ajouter aux composants. C0440 repère un tissu maternel ; ce n’est ni une lumière vasculaire ni un prolongement obligatoire du trajet testé dans V0041.

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0121 | Liquide C0434 dans C0433 ↔ amnios C0437 ; annoter région recouvrant le placenta C0419 versus région réfléchie et, si échantillonné, ensemble membranaire C0439 comprenant les repères C0437 et C0438 | G15 / L06 | AGE-00. V0041 documente seulement le passage sur prélèvement ou la localisation cellulaire. Ni le sens net in vivo, ni le destinataire sanguin, ni un trajet obligatoire passant par C0440 ne sont établis. |

Ne pas assimiler K0121 au transfert à l’interface placentaire C0423/K0113. Si une mesure concerne l’ensemble C0439, ne pas la comptabiliser à la fois sur l’amnios et sur le chorion. Les quatre fiches sont reportées pour le moteur ; le lien reste proposé. Total : **440 fiches** (89 distinctes, 198 agrégées, 153 reportées), **121 liaisons** et **41 preuves candidates**. Aucun code modifié.

## 44. V0042 · Arrivée artérielle rénale après la naissance

**Preuve candidate**, AGE-01/02, G03 / L03, C0104 et K0011. Complète V0005 sans en reprendre l’observable : un signal dans l’artère rénale ne mesure pas ce que filtre le glomérule (K0012), ni le volume qui atteint la vessie. Ne pas prolonger les résultats prénataux de V0033 après la naissance.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [PMID 2036563](https://pubmed.ncbi.nlm.nih.gov/2036563/) | Doppler duplex des artères rénales chez 89 nouveau-nés sains à terme pendant les trois premiers jours. L’étude distingue les vitesses de l’indice de Pourcelot et signale une dispersion des vitesses dès les premières 24 h. | Comparer des fenêtres postnatales et des indices homologues. Ne pas interpréter un indice sans unité comme une résistance hydraulique mesurée. |
| [PMID 15156298](https://pubmed.ncbi.nlm.nih.gov/15156298/) | Doppler au quatrième jour chez 100 nouveau-nés à terme, 200 reins ; comparaison entre artères centrales et intraparenchymateuses. | Garder le site de mesure ; deux reins ne sont pas deux participants. La fenêtre du quatrième jour n’est pas un suivi individuel de la première étude. |
| [PMID 1561347](https://pubmed.ncbi.nlm.nih.gov/1561347/) | Comparaison des estimations Doppler de débit de l’artère rénale au débit cardiaque pendant la première semaine, avec groupes distincts : 19 nouveau-nés sains à terme et 22 prématurés. | Retenir le groupe à terme pour ce rapprochement ; ne pas agréger les groupes. Une estimation volumique n’est pas la vitesse ponctuelle des deux autres séries ; ne pas la convertir à partir d’un calibre supposé. |

**Règle de contrôle** : distinguer vitesse (site, phase du cycle), indice construit sur la forme d’onde, débit volumique estimé et filtration mesurée séparément. N’ajuster ni une trajectoire de filtration ni un débit urinaire à partir de la seule évolution du signal artériel. Aucun profil qualifié ou donnée individuelle importée. Total : **440 fiches**, **121 liaisons** et **42 preuves candidates**. Aucun code modifié.

## 45. K0122 et V0043 · Du débit rénal au remplissage de la vessie

Le registre existant contient déjà C0080–C0085 pour la papille, les calices, le bassinet, l’uretère et la vessie. La chaîne K0013 se termine à C0120, flux d’urine sortant de la frontière rénale, tandis que K0055 porte sur la séparation des espaces pelviens et K0118 sur le cas fœtal. Le raccord de transit général ne demande donc aucun nouveau doublon anatomique.

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0122 | Effluent C0120 → sortie papillaire (C0080) → calices C0081/C0082 → bassinet C0083 → uretère C0084 → remplissage C0085 | G03 | Distinguer débit rénal, transit et variation de stock vésical ; les repères anatomiques ne justifient pas un débit indépendant à ajouter pour chaque segment. Raccord de référence général, pas preuve pour tous les âges. |

**Rapprochement TH08 par contexte**, vérifié dans les [folios 63–65](P01_AUDIT_TH08_H306_FOLIOS063_065.tsv) :

- H3.06.00.4.00001–00009 : région du bassinet C0083 ; ce groupe inclut les repères de paroi et de revêtement, qui ne sont pas chacun un conduit.
- H3.06.01.0.00001–00005 : contexte de l’uretère C0084 ; la couche musculaire et l’épithélium ne désignent pas la lumière.
- H3.06.02.0.00001–00012 : contexte vésical C0085 ; distinguer la paroi du contenu. Le renvoi H2.00.02.0.02038 reste une référence cytologique, pas un volume d’urine.

Ces plages renseignent le **rattachement régional** de 26 codes propres, pas leur équivalence individuelle aux trois C ni une décision sur le grain. La sortie urétrale, sa commande et le contrôle de vidange restent à décrire séparément du transit entrant.

### V0043 · Événements à la frontière urétéro-vésicale

**Preuve candidate**, G03/K0122, référence adulte ; les fenêtres d’hydratation des protocoles ne sont pas des profils basaux universels.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Cox et al., PMID 1566665](https://pubmed.ncbi.nlm.nih.gov/1566665/) | 15 volontaires sans symptôme, observés par Doppler jusqu’à 30 min après hydratation orale. Pics de vitesse, durée des jets, intervalles, phases d’écoulement et de repos. | Comparer les séries par côté, dans la fenêtre étudiée ; ne pas imposer une fréquence constante, transformer un pic en débit continu, ni supposer la symétrie instantanée. |
| [Baker et Middleton, PMID 1529841](https://pubmed.ncbi.nlm.nih.gov/1529841/) | Dix volontaires sains, deux examens après hydratation, avant puis après des cycles de vidange et remplissage. Les jets visibles au premier examen ne l’étaient plus au second, malgré la diurèse rapportée. | Comparateur de détectabilité : un signal absent ne suffit pas à conclure à l’absence de transit. Séparer observation dépendante de la différence de concentration des liquides et débit réel. Les deux publications partagent un auteur ; l’indépendance des participants n’est pas établie. |

Ne pas déduire la production rénale, la filtration glomérulaire ou le volume résiduel post-mictionnel de la seule fréquence des jets. Les âges pédiatriques, le vieillissement et une preuve quantitative du transit restent ouverts ; aucune donnée individuelle importée. Total : **440 fiches**, **122 liaisons** et **43 preuves candidates**, sans profil ni code qualifié.

## 46. K0123 et V0044 · Vidange vésicale et développement après la naissance

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0123 | Contenu de C0085 → passage par C0086 → sortie externe | G03 | Postnatal. Distinguer quantité vidée, résidu, temps entre deux mictions et débit de vidange ; ne pas assimiler remplissage K0122, sortie de C0120 ou trajet prénatal K0118 à la vidange. Commande neuromusculaire, pression locale et mécanisme de continence restent à détailler. |

Rapprochement TH08 par contexte : H3.06.02.0.00001–00012 (vessie) et H3.06.03.0.00001–00012 (urètre féminin) sont rattachés à C0085 et C0086 pour le suivi des régions, sans faire d'une couche de paroi un volume ni réutiliser le premier groupe de 12 codes comme 12 nouveaux codes. H3.06.04.0.00001 est un renvoi vers le folio 78 pour le territoire masculin, distinct du précédent ; ne pas en extrapoler les propriétés.

### V0044 · Variabilité physiologique du volume vidangé et résiduel

**Preuve candidate**, G03/K0123, AGE-02 à AGE-04. La vidange ne démontre ni l'absence de résidu ni le débit rénal dans la même période.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [Gladh et al., PMID 10679834](https://pubmed.ncbi.nlm.nih.gov/10679834/) | 51 nouveau-nés sains de 3 à 14 jours, observés pendant 4 h, avec enregistrement des mictions, résidus et contexte de veille, alimentation et sommeil. | Séparer fréquence, volumes et résidus ; ne pas convertir cette fenêtre en rythme quotidien fixe, ni supposer la vidange complète après chaque événement. |
| [PMID 15947669](https://pubmed.ncbi.nlm.nih.gov/15947669/) | Cohorte longitudinale de 59 enfants en bonne santé, observations espacées pendant les six premières années, avec volumes, résidus et acquisition du contrôle vésical. | Distinguer évolution au fil des visites et variation au cours d'une visite ; ne pas assimiler acquisition comportementale et maturation mécanique isolée. L'étude de la même cohorte potentielle jusqu'à 3 ans (PMID 11061923, même effectif détaillé) ne compte pas comme réplication indépendante sans preuve. |
| [PMID 23595887](https://pubmed.ncbi.nlm.nih.gov/23595887/) | 1 128 enfants retenus de 4 à 12 ans, deux mesures successives du débit et du résidu ; comparaison du premier résultat et du plus petit des deux, dans un sous-ensemble soumis au critère de volume émis des auteurs. | L'agrégat du second protocole n'est pas une moyenne ni un résidu à chaque miction. Ne pas dériver de seuil logiciel à partir des seuils cliniques de l'article ; sélection et définition des variables doivent rester visibles. |

Règle de contrôle : rythme, volume émis et résidu sont des observables distincts. Aucune de ces séries ne qualifie à elle seule une commande neuromusculaire ni une courbe d'âge continue ou les profils adulte et âgé. Droits des séries non vérifiés, aucune demande et aucune importation. Aucun profil qualifié ou code modifié.

### V0045 · Observables de vidange à l'âge adulte et au grand âge

**Preuve candidate**, G03 / K0123, AGE-06 à AGE-08. Le journal des mictions observe le comportement et les volumes émis sur un intervalle donné ; le volume maximal émis pendant cet intervalle n'est pas la capacité mesurée de façon instrumentale, ni le résidu.

| Source primaire | Observables | Contrôle proposé et limites |
|---|---|---|
| [PMID 17638309](https://pubmed.ncbi.nlm.nih.gov/17638309/) | Journaux de trois jours chez 92 hommes sans symptômes déclarés, 20,6–84,6 ans. Fréquence, volume émis par événement et cumul sur 24 h. | Comparer les jours et les définitions du volume ; le cumul ne démontre pas à lui seul la production rénale contemporaine et ne mesure pas ce qui reste dans la vessie. |
| [PMID 17315222](https://pubmed.ncbi.nlm.nih.gov/17315222/) | Journaux de trois jours chez 161 femmes sans symptômes déclarés, 19,6–81,8 ans, avec critères déclaratifs supplémentaires relatifs aux opérations et maladies/médicaments affectant la fonction urinaire. | Contraste distinct ; distinguer fréquence, maximum observé et volume journalier, sans déduire une courbe d'âge individuelle. Vérifier la réutilisation éventuelle de cohortes dans d'autres analyses avant de compter des répétitions indépendantes. |
| [PMID 17285577](https://pubmed.ncbi.nlm.nih.gov/17285577/) | 24 femmes asymptomatiques de 22 à 80 ans retenues après sélection, réparties avant, pendant et après la ménopause. Associe journal, débitmétrie et vidéo-urodynamique ; les auteurs rapportent séparément capacité cystométrique et maximum émis dans le journal. | Ne pas donner au maximum du journal la valeur d'une capacité instrumentale ; les observations de groupes de maturation ne constituent pas une trajectoire suivie. |

Il s'agit de plages globales d'âge, sans effectif octogénaire établi ni validation d'un profil âgé. Ne pas imposer une loi de vieillissement à partir de ces groupes ; garder méthode, sexe, sélection et période. La relation pression-débit et sa commande ne sont pas établies par le seul journal. Pas de seuil logiciel, d'utilisation clinique ou de réutilisation de données individuelles. Aucun profil qualifié ni code modifié.

**Total vérifié dans la carte : 440 fiches, 123 liaisons et 45 preuves candidates.** Aucun statut logiciel ni profil d'âge qualifié.

## 47. Frontière glomérulaire : espace, tissu et barrière

[Registre C0441–C0445](P01_REGISTRE_J0_MICROSTRUCTURE_GLOMERULAIRE.tsv). La capsule C0090 (structure) est distincte de l’espace C0441. Le filtrat reçu n'est pas stocké dans le tissu de la capsule. K0012 décrit la traversée de C0092 entre C0089 et C0441 ; K0013 commence à C0441. C0440 et les autres fiches ne sont pas modifiées. Les sous-composantes C0443–C0445 ne sont pas des filtres indépendants ; C0442 n'est pas une lumière. C0091 reste le podocyte.

| Code(s) TH08 | Folio | Fiche ou rattachement | Limite |
|---|---:|---|---|
| H3.06.00.0.01001 | 61 | C0071 | Repère d'organe ; latéralité C0072/73 n'est pas un code anatomique distinct ici. |
| H3.06.00.0.01003 | 61 | C0078 | Enveloppe fibreuse, distincte du glomérule. |
| H3.06.00.0.01005 | 61 | C0074 | Région corticale, sans distribution des néphrons déduite. |
| H3.06.00.0.01013 | 61 | C0075 | Région médullaire, pas un gradient quantifié. |
| H3.06.00.0.01014 | 61 | C0079 | Repère pyramidal. |
| H3.06.00.0.01020 | 61 | C0080 | Repère papillaire, pas un volume. |
| H3.06.00.1.00001 | 61 | C0087 | Unité générique ; proportions des catégories .00002–.00007 non fixées. |
| H3.06.00.1.00008 | 61 | C0088 | Corpuscule, distinct du seul réseau capillaire. |
| H3.06.00.1.00013 | 61, renvoi 64 | C0105 | Vaisseau entrant. |
| H3.06.00.1.00014 | 61, renvoi 64 | C0106 | Vaisseau sortant ; ne pas confondre avec l'effluent urinaire. |
| H3.06.00.1.00015 | 61 | C0090 | Structure capsulaire. |
| H3.06.00.1.00020 | 62 (deux mentions) | C0091 | Cellule du côté viscéral, une seule fiche. |
| H3.06.00.1.00021 | 62 | C0441 | Lumière recevant le filtrat. |
| H3.06.00.1.00023 | 62 | C0442 | Repère tissulaire, pas le réseau de lumière. |
| H3.06.00.1.00026 | 62, renvoi 64 | C0089 | Réseau capillaire, ne pas sommer au vaisseau individuel .00027. |
| H3.06.00.1.00028 | 62 | C0443 | Cellule endothéliale locale. |
| H3.06.00.1.00029 | 62 | C0444 | Membrane basale ; feuillets .00030–.00032 ne sont pas trois filtres indépendants. |
| H3.06.00.1.00035 | 62 | C0445 | Structure de la fente. |
| H3.06.00.1.00038 | 62 | C0093 | Région proximale. |
| H3.06.00.1.00048 | 62 | C0094 | Ensemble de l'anse, à ne pas additionner aux branches. |
| H3.06.00.1.00049 | 62 | C0095 | Branche descendante générique. |
| H3.06.00.1.00050 | 62 | C0096 | Branche ascendante générique. |
| H3.06.00.1.00061 | 63 | C0097 | Région distale ; garder séparé le découpage de la portion droite .00062 et celui de l'anse, sans créer un double segment physiologique. |
| H3.06.00.1.00066 | 63 (deux mentions) | C0102 | Interface macula densa ; étiquettes cellulaires distinctes .00067 et H3.06.00.2.00002 non fusionnées. |
| H3.06.00.1.00077 | 63 | C0098 | Conduit collecteur, pas un deuxième néphron. |
| H3.06.00.2.00001 | 63 | C0101 | Complexe juxtaglomérulaire ; sa catégorie n'ajoute pas une boucle quantitative par elle-même. |

Ces 26 codes propres sont des propositions ciblées, déjà comptés dans les 175 H3.06, et non de nouveaux codes de source à ajouter. Les autres codes, notamment sous-types segmentaires et types de cellules principaux/intercalaires dans plusieurs territoires, ne sont pas réassignés dans cette tranche. Les observations V0005, V0042 mesurent la filtration et l'arrivée rénale par des méthodes distinctes ; elles ne valident pas la perméabilité d'une sous-couche ni la distribution régionale du débit. Aucun profil ni statut logiciel n'est qualifié.


## 48. Commande pelvienne : repères périphériques, stockage et vidange

[Registre C0446–C0455](P01_REGISTRE_J0_COMMANDE_PELVIENNE.tsv).

Les codes TA2 sont vérifiés dans la source officielle : [partie V](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=46), [partie III](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-3.pdf#page=23), [partie II](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-2.pdf#page=67). TA04 2421 et 2422 désignent des repères sexués distincts ; 2423 et 2424 sont d'autres repères féminins dont le grain reste à instruire, pas des synonymes à fusionner. Les organes C0085/C0086 existants restent uniques et C0393 reste le repère du tronc sympathique. Distinction importante entre splanchniques sacrés (6636) et pelviens (6685) ; ne pas déduire une identité d'innervation de la proximité du nom ou du territoire.

### Raccords proposés — commande et voies périphériques de la vidange

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0124 | Repères autonomes : C0448/C0449, C0446 (rattaché anatomiquement au territoire sympathique C0393), C0447 ; raccords régionaux avec C0450, branches vésicales C0451 et territoire C0085/C0453 (topologie, sans sens fonctionnel imposé) | G12 / G03 | Anatomie des voies, pas une loi de commande efférente : afférences, types de fibres, conduction, récepteurs, centres de commande et effet fonctionnel sur le stockage ou la vidange restent à instruire. |
| K0125 | Repères périphériques C0452 et C0450 vers le territoire urétral C0086 (C0454 ou C0455 selon anatomie) ; distinguer leur apport et la coordination avec C0453 | G12 / G03 | Ne pas traiter la voie pudendale comme seule origine de toute innervation urétrale, ne pas assimiler l'activité du nerf mixte à une commande motrice isolée. Aucun scénario de contraction simultanée fixé. |

Sources anatomiques primaires, distinctes de preuves fonctionnelles : [PMID 12589666](https://pubmed.ncbi.nlm.nih.gov/12589666/) décrit la convergence des trois familles de voies vers le plexus inférieur sur dissection ; [PMID 27956200](https://pubmed.ncbi.nlm.nih.gov/27956200/) étude anatomique féminine sur cadavres, branches vers vessie et contrôles histologiques des tissus prélevés ; [PMID 19760755](https://pubmed.ncbi.nlm.nih.gov/19760755/) dissection du territoire urétral membraneux décrit des apports du plexus inférieur et du nerf pudendal. Ces résultats ne prouvent ni le signal d'activation ni les pressions ou débits pendant une miction ; les variantes anatomiques sont à conserver. Les branches et les sens de signal ne doivent pas être déduits d'une géométrie unique. V0044–V0045 sont des preuves candidates complémentaires sur la vidange, mais ne mesurent pas la commande centrale. Prochaine recherche distincte : données humaines synchrones sur l'état vésical, signal cérébral et sortie, avec limites de la méthode. Aucun nouveau V ici, aucun profil qualifié.

**Total du registre après ces ajouts : 455 fiches (89 distinctes, 198 agrégées, 168 reportées), 125 liaisons et 45 preuves candidates.** Aucun statut logiciel ni profil d'âge qualifié.

## 49. Registres détaillés et raccords complémentaires J0

Les fiches ci-dessous correspondent aux repères anatomiques, histologiques et fonctionnels à instruire, et non à des composants de simulation déjà implémentés. Les sources sont identifiées par leur nomenclature et leur code ; un rattachement régional ne constitue pas une équivalence individuelle. L'état logiciel de toutes ces nouvelles fiches est `NON_EVALUE`, choix proposé `deferred`. Une relation de parenté n'est ni une connexion causale ni un stock supplémentaire. Les liens de contexte, variantes et renvois discordants doivent rester distincts.

| Identifiants | Registre | Fiches |
|---|---|---:|
| C0456–C0460 | [relais spinaux](P01_REGISTRE_J0_RELAIS_SPINAUX.tsv) | 5 |
| C0461–C0468 | [commande autonome cardiorespiratoire](P01_REGISTRE_J0_COMMANDE_AUTONOME_CARDIORESPIRATOIRE.tsv) | 8 |
| C0469–C0478 | [meninges lcr](P01_REGISTRE_J0_MENINGES_LCR.tsv) | 10 |
| C0479–C0488 | [ventricules cerebraux](P01_REGISTRE_J0_VENTRICULES_CEREBRAUX.tsv) | 10 |
| C0489–C0504 | [paroi thoracique](P01_REGISTRE_J0_PAROI_THORACIQUE.tsv) | 16 |
| C0505–C0523 | [muscles thorax](P01_REGISTRE_J0_MUSCLES_THORAX.tsv) | 19 |
| C0524–C0543 | [tissus contractiles](P01_REGISTRE_J0_TISSUS_CONTRACTILES.tsv) | 20 |
| C0544–C0571 | [microstructure musculaire](P01_REGISTRE_J0_MICROSTRUCTURE_MUSCULAIRE.tsv) | 28 |
| C0572–C0594 | [microstructure cardiaque myogene](P01_REGISTRE_J0_MICROSTRUCTURE_CARDIAQUE_MYOGENE.tsv) | 23 |
| C0595–C0616 | [parois cardiaques vasculaires](P01_REGISTRE_J0_PAROIS_CARDIAQUES_VASCULAIRES.tsv) | 22 |
| C0617–C0643 | [arteres capillaires](P01_REGISTRE_J0_ARTERES_CAPILLAIRES.tsv) | 27 |
| C0644–C0671 | [veines lymphatiques](P01_REGISTRE_J0_VEINES_LYMPHATIQUES.tsv) | 28 |
| C0672–C0711 | [thymus tissus lymphoides](P01_REGISTRE_J0_THYMUS_TISSUS_LYMPHOIDES.tsv) | 40 |
| C0712–C0764 | [organes lymphoides secondaires](P01_REGISTRE_J0_ORGANES_LYMPHOIDES_SECONDAIRES.tsv) | 53 |
| C0765–C0796 | [populations sanguines](P01_REGISTRE_J0_POPULATIONS_SANGUINES.tsv) | 32 |
| C0797–C0848 | [production sanguine](P01_REGISTRE_J0_PRODUCTION_SANGUINE.tsv) | 52 |
| C0849–C0897 | [pharynx tonsilles](P01_REGISTRE_J0_PHARYNX_TONSILLES.tsv) | 49 |
| C0898–C0943 | [microstructure osseuse](P01_REGISTRE_J0_MICROSTRUCTURE_OSSEUSE.tsv) | 46 |
| C0944–C0978 | [ossification croissance](P01_REGISTRE_J0_OSSIFICATION_CROISSANCE.tsv) | 35 |
| C0979–C1028 | [cartilage jonctions](P01_REGISTRE_J0_CARTILAGE_JONCTIONS.tsv) | 50 |
| C1029–C1057 | [jonctions synoviales](P01_REGISTRE_J0_JONCTIONS_SYNOVIALES.tsv) | 29 |
| C1058–C1102 | [cellules epitheliales](P01_REGISTRE_J0_CELLULES_EPITHELIALES.tsv) | 45 |
| C1103–C1142 | [revetements epitheliaux](P01_REGISTRE_J0_REVETEMENTS_EPITHELIAUX.tsv) | 40 |
| C1143–C1193 | [epithelium glandulaire](P01_REGISTRE_J0_EPITHELIUM_GLANDULAIRE.tsv) | 51 |
| C1194–C1219 | [conduits glandes endocrines](P01_REGISTRE_J0_CONDUITS_GLANDES_ENDOCRINES.tsv) | 26 |
| C1220–C1256 | [glandes salivaires](P01_REGISTRE_J0_GLANDES_SALIVAIRES.tsv) | 37 |
| C1257–C1280 | [microstructure salivaire](P01_REGISTRE_J0_MICROSTRUCTURE_SALIVAIRE.tsv) | 24 |
| C1281–C1310 | [commande salivaire](P01_REGISTRE_J0_COMMANDE_SALIVAIRE.tsv) | 30 |
| C1311–C1349 | [territoire gustatif](P01_REGISTRE_J0_TERRITOIRE_GUSTATIF.tsv) | 39 |
| C1350–C1379 | [afferences orales laryngees](P01_REGISTRE_J0_AFFERENCES_ORALES_LARYNGEES.tsv) | 30 |
| C1380–C1405 | [complexe solitaire parabrachial](P01_REGISTRE_J0_COMPLEXE_SOLITAIRE_PARABRACHIAL.tsv) | 26 |
| C1406–C1442 | [relais thalamiques insula](P01_REGISTRE_J0_RELAIS_THALAMIQUES_INSULA.tsv) | 37 |
| C1443–C1493 | [telencephale basal amygdale](P01_REGISTRE_J0_TELENCEPHALE_BASAL_AMYGDALE.tsv) | 51 |
| C1494–C1542 | [hypothalamus preoptique](P01_REGISTRE_J0_HYPOTHALAMUS_PREOPTIQUE.tsv) | 49 |
| C1543–C1609 | [interface hypophysaire](P01_REGISTRE_J0_INTERFACE_HYPOPHYSAIRE.tsv) | 67 |
| C1610–C1654 | [pin thyr parathyr surrenales](P01_REGISTRE_J0_PIN_THYR_PARATHYR_SURRENALES.tsv) | 45 |
| C1655–C1697 | [cellules gep paraganglions](P01_REGISTRE_J0_CELLULES_GEP_PARAGANGLIONS.tsv) | 43 |
| C1698–C1723 | [pancreas exocrine](P01_REGISTRE_J0_PANCREAS_EXOCRINE.tsv) | 26 |
| C1724–C1762 | [vesicule voies biliaires](P01_REGISTRE_J0_VESICULE_VOIES_BILIAIRES.tsv) | 39 |
| C1763–C1797 | [microarchitecture hepatique](P01_REGISTRE_J0_MICROARCHITECTURE_HEPATIQUE.tsv) | 35 |
| C1798–C1847 | [segmentation vasculaire hepatique](P01_REGISTRE_J0_SEGMENTATION_VASCULAIRE_HEPATIQUE.tsv) | 50 |
| C1848–C1914 | [vaisseaux splanchniques](P01_REGISTRE_J0_VAISSEAUX_SPLANCHNIQUES.tsv) | 67 |
| C1915–C1966 | [paroi digestive oesophage](P01_REGISTRE_J0_PAROI_DIGESTIVE_OESOPHAGE.tsv) | 52 |
| C1967–C2021 | [estomac](P01_REGISTRE_J0_ESTOMAC.tsv) | 55 |
| C2022–C2061 | [intestin grele](P01_REGISTRE_J0_INTESTIN_GRELE.tsv) | 40 |
| C2062–C2121 | [gros intestin](P01_REGISTRE_J0_GROS_INTESTIN.tsv) | 60 |
| C2122–C2185 | [canal anal continence](P01_REGISTRE_J0_CANAL_ANAL_CONTINENCE.tsv) | 64 |

**Rectifications de traçabilité** : C0701/C0702 conservent le renvoi discordant imprimé au folio 91 et utilisent le code du folio 28 comme référence principale ; C0203/C0834 restent dans le contexte plaquettaire du folio 27. C1284 est rattaché à C1361, C1283 est enrichi par TNA 1003 ; ces repères n'imposent aucun trajet synaptique. C0110, C0148/C0149 et C0150 précisent leur parent anatomique, sans changer l'état logiciel. Le parent de C0156 devient le contenu colique C2119 et K0030 désigne cette même frontière de récupération (pas un second flux). Les références de source enrichies conservent les anciennes références. 

### Raccords proposés, à vérifier expérimentalement

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0126 | C0479 ↔ C0480 ↔ C0481 ↔ C0482 ↔ C0483 ; C0474 contenu transporté | G08 / G12 | Conserver les volumes par côté et les flux signés sur des frontières précises. Pas de sens imposé à chaque instant, ni d'équivalence entre déplacement oscillatoire et production nette. |
| K0127 | C0483 ↔ C0484 (par côté) ↔ C0473 ; branche distincte C0483 ↔ C0485 ↔ C0473, dont les citernes sont des régions | G08 / G12 | Ne pas compter les repères d'ouverture comme des volumes indépendants et ne pas imposer des fractions identiques. Le passage au canal central, le retour veineux/lymphatique et la production du LCR restent à instruire, pas de cycle complet. |
| K0128 | C0489 et C0492 reliés par C0493/C0494 ; continuité antérieure via C0495, C0490 et C0496/C0497/C0498 vers C0491 selon région ; C0499/C0500 repères des contraintes sternales. | G02 / G06 | Déterminer pour chaque niveau et côté les contacts existants et les articulations distinctes ; vérifier la géométrie et les mouvements relatifs, sans imposer contact tuberculaire à toutes les côtes ni jonction sternale à chaque étage ; distinguer déformation du cartilage, rotation et translation. |
| K0129 | C0060/C0061 et C0501/C0502 dans C0504 transmettent une action aux pièces C0489–C0492 ; C0503 géométrie observée, contexte C0059 et C0046–C0048 de K0009. | G02 / G06 | Vérifier séparation activation et déplacement, contraintes passives, pression et volume. Ne pas sommer une force de paroi et celles des mêmes actionneurs déjà portées par K0009 ; pas d'axe ou courbe de force imposés. |
| K0130 | C1232 → C1237 → C1227 → contenu C1226 | G05 | Route anatomique parotidienne vers le vestibule C1223. Instance par côté ; branches, accessoire C1238 et pressions locales à préciser. C1227 est l'interface, pas une source supplémentaire. |
| K0131 | C1242 → C1243 → C1228 → contenu C1226 | G05 | Route submandibulaire vers le plancher de la cavité propre C1224. Ne pas supposer une branche unique, distinguer sortie et production. |
| K0132 | C1239 → C1240 (si présent) → C1228 directement OU raccord C1243 ; C1241 (si présents) → cavité C1224 au niveau du pli C1229 ; destination C1226 | G05 | Trois configurations documentées, à préciser par côté : présence et raccord du majeur, conduits mineurs multiples. La confluence avec K0131 n'ajoute pas une deuxième fois le débit commun et n'implique pas un reflux. Pas de topologie universelle ni nombre fixé. |
| K0133 | Portion terminale C1259 (type local C1261–65 selon territoire) ↔ raccord C1273 lorsque présent ↔ réseau de conduits C1272/74–78 selon architecture ↔ voie de sortie régionale K0130–32 ou sortie locale mineure à tracer | G05 | Connectivité anatomique conditionnelle, ne pas imposer passage obligatoire par tous les segments ou ajouter deux fois les segments classés sous plusieurs axes. Ni direction instantanée, ni transport ionique, ni rendement déduit. Existence du type et raccord par glande à vérifier. |
| K0134 | C1281 → C1286/C1285 → C1288, communication avec C1289 → C1290/C1291, puis C1293 vers C1242 et connexions C1292/C1294 vers C1239 selon trajet | G05/G12 | Topologie efférente proposée, séparer fibres de passage, relais et cibles ; ganglion C1295 et rameaux associés conditionnels. Distinguer afférences gustatives de la commande et ne pas imposer un gain ou un débit ; contrôler V0057 séparément. |
| K0135 | C1282 → C0461 → C1296/C1297 → C1298 → C1299 ↔ C1301/C1300 → C1302 et C1232 ; connexions C1303/C1307/C1308/C1309/C1310 à caractériser | G05/G12 | Chemin efférent de référence proposé, non exclusif ; distinguer communications du facial et plexus périartériels, racines sympathiques et parasympathiques ; aucune transduction ou cinétique déduite. Ne pas compter deux fois la sortie K0130. |
| K0136 | Milieu salivaire C1226 et accès local aux reliefs C1326–C1335 ↔ pore C1338 du bourgeon C1337 ; catégories C1339–C1345 et trajets locaux C1346–C1349 ; contribution glandulaire C1252 à documenter | G05/G13/G12 | Distinguer interface de contact, composition locale, transduction cellulaire, signal afférent et perception ; ne pas supposer que chaque papille contient des bourgeons, que chaque cellule déclenche une fibre, ni transformer toute fibre périgemmale en signal gustatif. Mesurer séparément le débit et la composition V0057. |
| K0137 | Territoires des bourgeons C1337/C1312 et fibres locales C1347–49 ↔ voies C1289/C1288 → C1287/C1286 et C1306/C0461 → C1305, vers C1283 selon catégorie de fibres | G13/G12 | Séparer VII gustatif, IX gustatif et sensibilité somatique V3 C1284/C1363 ; territoires et communications se recouvrent, aucune frontière exclusive présulcale/postsulcale. Trajets proposés, pas de cartographie fonctionnelle synapse par synapse. |
| K0138 | Territoire du voile C1352 et instances de C1337 ↔ C1370 (C1371/72), région de C1366, C1368/C1367 vers C1287/C1286 puis C1283 comme itinéraire candidat ; C1364/C1365/C1369 et C1363 pour composantes somatiques à distinguer | G13/G12/G05 | Sources de perception palatine et connectivité anatomique distinctes, pas une preuve de tout le parcours. Le ganglion autonome C1366 n'est pas automatiquement un relais synaptique sensoriel ; trajet de passage à différencier de la sécrétion et des réseaux sympathiques. |
| K0139 | C1358/C1359/C1360 et muqueuse C1357 ↔ ramifications C1376/C0467/C0463 ; C1374/75 et C1283 sont des relais candidats à caractériser selon fibres | G13/G12/G02 | Séparer localisation de bourgeons gustatifs, topologie des terminaisons nerveuses, modalités diverses et réflexes protecteurs. Pas d'affirmation que toutes les fibres internes sont gustatives ou toutes les structures présentent des bourgeons. Aucun gain de toux, délai ou cinétique déduits. |
| K0140 | Afférences K0137–39 et autres voies viscérales à distinguer (C0461, C0463 et contexte K0008) ↔ tractus C1391 et complexe C1283 (C1381–90), région voisine C1380/C1392 | G12/G13/G02 | Séparer territoire de relais, voie fibreuse et modalités d'information. Aucun sous-noyau affecté par défaut au goût, baroréflexe, chimiosensibilité ou commande respiratoire ; distinguer topographie et activité. V0059 candidat. |
| K0141 | C1283, C1395–1404 et C1405 : relations centrales candidates à caractériser, avec C1393/C1394 et C1281/C1282 comme régions efférentes distinctes | G12/G13/G02/G05 | Aucune obligation pour les fibres gustatives de relayer dans C1395. Séparer voies ascendantes, traitement autonome et contrôle moteur ; une coactivation ne démontre ni synapse ni causalité. Pas de duplication des populations partiellement recouvrantes. |
| K0142 | C1406/C1283 et fibres centrales C1405 ↔ territoires thalamiques candidats C1412/C1416/C1417, à distinguer de C1413/C1418 et des autres noyaux C1409/C1410 | G12/G13 | Topologie à vérifier, pas une démonstration de la terminaison VPMpc, du trajet de décussation ni d'un passage obligatoire dans le complexe parabrachial C1395. Conserver séparément les voies somatosensitives. |
| K0143 | Régions thalamiques candidates C1408/C1412 ↔ C1429 et territoires operculaires C1420/C1425/C1428 ; contextes C1423/C1426/C1441/C1442, subdivisions insulaires C1435–39 | G12/G13 | Rapprochement de territoires décrits, et non preuve d'une transmission ou projection monosynaptique. Ne pas identifier chaque gyrus à une qualité gustative ni assimiler la préférence ou la commande de déglutition à l'identification du goût. V0058/V0059 contextuels. |
| K0144 | C1447 ↔ C1471 ↔ C1453, voisinages C1459/C1408/C0479/C0242 | G12 / G13 | Trajet de la strie terminale et association amygdale-lit de la strie : topologie candidate issue de la tractographie humaine ; ne pas assimiler trajectoire et direction synaptique, ni affecter une loi de commande ou de goût. |
| K0145 | C1447 ↔ C1492 ↔ C1445/C1446/C1408/C0242 et contexte C1455/C1456/C1442 ; C1493 et C1472 distincts | G12 / G13 | Réseau amygdalofuge ventral, rapprochements topographiques et territoires traversés ; distinguer faisceau unciné, strie terminale et fibres amygdalotegmentales. Pas de preuve de connexion individuelle obligatoire, ni signe ou gain d'effet. |
| K0146 | C1504 / C1505 → branches C1539 / C1540 de C1538 → repère C0241 dans C0240 | G03 / G12 / L03 | Raffinement anatomique de K0056 uniquement ; même libération C0112 vers K0017 une seule fois. Ni identité peptide-cellule, ni projection exclusive, ni cinétique déduite des dosages postmortem. Ne pas ajouter un second flux au bilan. |
| K0147 | Entrée rétinienne (à détailler) ↔ C1541 ↔ C1503, repères axonaux à préciser | G12 / G13 / L05 | Le traçage sur cerveaux humains établit un trajet candidat, pas transmission bilatérale quantitative ni réponse circadienne. Les relations orientées et observables vivantes restent à documenter ; pas de loi proposée. |
| K0148 | C1546 / C1580 ↔ réseau primaire C1596 → C1603 / C1604 de C0342 → réseau secondaire C1605 / C1606, région C1568 | G08 / G12 / G07 | Raffinement anatomique de K0090 ; origines des deux branches différentes à préciser. C1594/C1595/C1602 apports variables et C1607/C1608 territoires distincts. Aucune duplication de flux porte, aucun taux de sécrétion, aucune loi de polarité extrapolée. |
| K0149 | Territoires C1543 / C1544 / C1545 / C1546, voisinage C0481 et interfaces C1586/C1587/C1609 à individualiser | G03 / G08 / G12 | Carte de voisinages à instruire localement, pas une chaîne commune ni une perméabilité attribuée à chaque organe. Ne pas confondre échange avec signal nerveux, drainage ou production nette de LCR. |
| K0150 | C1624 dans C1620 ; frontière C1621 ; voisinage des capillaires C1627 et lymphatiques C1628 | G08 / G12 / G07 | Raffinement anatomique de K0059/K0080/K0087. Distinguer stockage folliculaire, passage épithélial, apport sanguin et retour. Pas de flux lymphatique de colloïde déduit du voisinage. C1623 est une population distincte, non une transformation obligatoire de C1621. |
| K0151 | C1633 → régions C1636/C1637/C1640 dans C0110 ; C0247, C1644–C1647 et drainage local C1648/C1649 à distinguer | G03 / G12 / G08 | Raffinement de K0057, flèche de classement spatial et non flux ou migration mesurée. Ne pas dupliquer C0111 ni assigner un trajet identique à tous les vaisseaux. Zonation variable selon maturation ; pas de loi de conversion ou débit imposé. |
| K0152 | C1655 contient les îlots C0150 ; populations C1656/C1657 et signaux distincts C0152/C0151 de K0028 ; contexte local C1658/C1666 | G05 / G12 | Raffinement de K0028, mêmes signaux et stocks, pas de voies supplémentaires comptées. Ne pas convertir la proportion de cellules ou la quantité d'ARN en débit hormonal ; documenter les couplages paracrines selon une source distincte. |
| K0153 | C0068 avec populations locales correspondant à C1674 et C1677 ; interface avec sang et trajet C0462/C0461 à instruire, vers commande K0008 | G02 / G12 | Distinct de la baroréception K0075 ; préciser la réponse locale, la transmission et la ventilation par trois preuves séparées. Aucun mécanisme carotidien attribué par défaut aux autres paraganglions C1678–C1696. |
| K0154 | C1701/C1702 dans C0148 ; C1703 à l'interface de C1704 ; voisinages et raccords C1704/C1705/C1706 vers réseau C0149 et C1710 avec variantes | G05 | Raffinement de K0027. Distinguer production acinaire, contribution canalaire, passage et stockage local ; C1707–09 précisent le revêtement d'un repère excréteur, pas un trajet obligatoirement supplémentaire ni un débit indépendant. Ne pas imposer une chaîne arborescente identique à chaque acinus. |
| K0155 | C1710 et C0146 vers C1722/C0130, via confluence C1713 si elle existe ; C1711 vers C1723/C0130 si continuité perméable ; C1715 et C1721 distincts | G05 | Raffinement de K0026/K0027. Séparer topologies avec et sans confluence commune, conduit accessoire sans sortie fonctionnelle, géométrie des papilles, et commande de chaque sphincter. Aucun flux additionnel ni double comptage du contenu déjà émis. Aucune loi de résistance, de motricité ou d'activation déduite. |
| K0156 | C0143 → C0144 ; raccords variables C1749–56, C1748 et C1747 vers C0146 ; C1733 ↔ C0145 selon état et continuité | G05 | Raffinement de K0026 : distinguer émission hépatique, itinéraire direct et passage par la vésicule. Ne pas imposer une confluence droite-gauche unique ni des branches de destination fixes ; C1747 agrège le réseau, pas un conduit supplémentaire. Le volume vésiculaire ne se compte qu'une fois ; le pli C1734 est une géométrie, pas une valve unidirectionnelle démontrée. |
| K0157 | C0145/C1746 et son revêtement C1726–28 ↔ contenu biliaire ; C1733 et C0146/C1738–39 vers C1722/C0130 selon arrangement K0155 | G05 | Raffinement de K0026 et K0155, pas une deuxième émission de bile. Séparer absorption/transformation locale, état de remplissage, contraction de paroi et contrôle des sorties propre au conduit biliaire, pancréatique et à l'ampoule éventuelle. C1742/37 repères cellulaires et glandulaires, pas de loi de sécrétion uniforme. Les couches et portions ne déterminent pas de pression ni de débit. |
| K0158 | C0138/C0140 vers branches C1782/C1781 et lit C1773 dans C0141 ; échanges à l'interface C1106/C1771 avec C0143 ; sortie vers C1792/C1793 et C0142 | G05 / G16 / G08 | Raffinement de K0025 et K0093 : conserver les apports séparés jusqu'au raccord documenté, ne compter qu'un retour agrégé. C1784/85/86 décrivent des voisins vasculaires et lymphatiques du territoire C1777, pas une jonction systématique ou une route lymphatique démontrée depuis chaque sinusoïde. C1772/74/75 et zones C1788–90 précisent des territoires cellulaires, pas des lois de gradient, de métabolisme ou de flux d'âge. |
| K0159 | C0143 et frontière C1769 vers réseau C0144, relais C1779/C1770 et C1783, sorties selon C1747–56 et K0156 ; C1742 à instancier près des conduits | G05 | Raffinement de K0026/K0156 : passage biliaire distinct de la lumière sanguine de K0158 ; respecter polarité et variantes de raccord, sans imposer chaque nom de canal comme un étage obligatoire. C1776 et C1778 sont des repères de frontière et voisinage, non un débit. Le lobule classique C1787, l'acinus C1794 et le lobule portal C1795 décrivent le même tissu sans tripler ses stocks. |
| K0160 | C0270 et C0271 (origines candidates), C1824–C1838 ; C0140 vers C1781 et C1773 ; C1830 vers le territoire de C0145 | G05 / G16 | Raffinement anatomique de K0025/K0158 : topologie individuelle des branches artérielles, origine et débouché à renseigner, ne pas assimiler artère commune, propre et apport hépatique total ; les départs non hépatiques et variantes restent distincts de la perfusion du parenchyme. Aucun débit fixé ni compensation postulée. |
| K0161 | C0366–68 et affluents vers C0138, C1839–47 vers C1782 et C1773 ; C1791–93 vers C0142/C0353–55 et C0028 ; repères C1805–23 | G05 / G16 / G08 | Raffinement de K0025/K0093/K0158 : distinguer territoires portaux, apport artériel, retour veineux, évacuation biliaire K0159 et voisinages. La construction du réseau doit admettre les variantes, pas une bifurcation obligatoire ni une partition commune des trois circuits. V0065 candidat ; K0117 prénatal distinct. |
| K0162 | C0270/C0271/C0272 vers C1824–38, C1848–92 et territoires C0436, C0124–29, C0145/C0147, C0190 ; connexions C1850/57 ↔ C1874/75 et C1886/87 selon variantes | G05 / G16 / G10 | Distribution artérielle digestive et splénique. Raffiner le versant artériel de K0160/K0158 sans attribuer au foie l'ensemble du débit splanchnique. Les réseaux locaux reliant les axes sont conditionnels ; distinguer topologie des artères, état de perfusion, échanges capillaires et transport lymphatique. Aucune loi de débit ou réserve de perfusion garantie. G10 pour rate C0190, pas fonction de renouvellement déduite des vaisseaux. |
| K0163 | Territoires digestifs et splénique vers C1893–1913, confluence conditionnelle C1914 et racines C0366–68/C0138 ; C1894 en contexte de paroi et reliquat C0370 ; suite K0161 vers C0141 | G05 / G16 / G08 | Raffinement du drainage en amont du foie : choisir destinations et confluences documentées, dont terminaisons de C0368 splénique, mésentérique supérieure ou angle de confluence. Ne sommer qu'une fois un sang au passage de chaque frontière. C1902/03 et C1895 peuvent décrire des voies se recouvrant ; ne pas imposer des lits séparés ni passage obligatoire par C1914. C1913 est du côté porte, les autres voies anorectales et retours systémiques restent à relier dans leurs registres, C1894 ne démontre aucun shunt physiologique. K0161 et K0158 traitent la portion intrahépatique, C0137/C0157 transport lymphatique distinct. |
| K0164 | C1916–20 ↔ C1921–24 ↔ C1925–30 et C1931–37 selon région ; C1938 en relation locale candidate avec C1926/C1929 et C1927 | G05 / G12 / G08 / G09 | Plan régional de paroi et interfaces de commande, échanges et soutien. Catégories et instances ne sont pas des stocks additifs. Pas de plexus obligatoire dans chaque région, pas de rythme, conductance, débit ou causalité déduit de la proximité. À détailler dans les territoires et articuler à K0048 et K0023/24 sans doubler le transfert. |
| K0165 | C0435/C0888 → C0891/C1965 → C1964 dans C0436 (C1945/46/49), paroi C1940 et C1961–63 ; C1941/C0523/C1948 voisins ; C1966 vers C0124 | G05 / G12 / G02 | Passage pharyngé et progression œsophagienne vers l'estomac, frontière topologique et zones actives à vérifier, non séquence imposée. Pour AGE-00 conserver K0119 et V0039 sans inventer volume ingéré ni destination mesurée. En postnatal distinguer pression, mouvement de paroi, état de la lumière et transit du bol ; ne pas assimiler C1947 à un sphincter ni rendre C1966 solidaire de C0523. Aucun flux supplémentaire de K0022, aucun débit de régurgitation/aspiration supposé. |
| K0166 | Lumière œsophagienne C1964 et frontière dynamique C1966, orifice C1986 → contenu gastrique C2021 ; régions C1985/C1987/C1989/C1991 et paroi C1974/C1979 à distinguer du contenu | G05 | Raffine K0165 en explicitant la destination ; ne pas créer un deuxième flux d'entrée. Distinguer déglutition, accommodation, distribution et mélange. Aucun volume ni loi de pression universels. |
| K0167 | Contenu C2021 ↔ frontière C1996 ↔ lumière intestinale C0130 (région duodénale C0126), motricité C1992 et muscle C1995 distincts du passage | G05 | Raffine K0022, ne crée pas une seconde vidange. Tenir compte d'un mouvement local potentiellement bidirectionnel et du bilan net ; les volumes régionaux doivent se partager le même stock. Pas de passage forcé à chaque contraction ni de fermeture tonique postulée. |
| K0168 | Lumière C0130 ↔ frontière C0134/C2045 et entérocyte absorbant C0133, chorion villositaire C2049 → voisinage capillaire C0135 ou lymphatique C0136 | G05 / G08 | Raffine K0023 et K0024, pas de deuxième débit. Le glycocalyx et la bordure sont des repères topologiques, et leurs mécanismes distincts restent à instruire. Ne pas faire passer tous les substrats par les deux routes ni supposer un transfert direct entérocyte-vaisseau sans interstitium. |
| K0169 | Crypte C0132, épithélium C2043/C2044, populations C2047/C2051/C2052 et villosité C0131 ; voisinage des repères lymphoïdes C2041/C2054–56/C0700 | G05 / G09 | Topologie et relations de renouvellement à instruire ; pas de loi de migration, durée de vie ni stimulation universelle. Distinguer identité cellulaire, distribution et fonctions observables ; ne pas assimiler nodule, population et interface. |
| K0170 | Lumière C0130 dans l'iléon terminal C2042 ↔ orifice C2070 ↔ contenu cæcal de C2119, zone neuromusculaire C2120 et papille C2069 en contexte ; C2074 ↔ C2075 en branche | G05 | Raffinement de la sortie grêle de K0022, pas de flux doublé. Distinguer mouvements locaux, débit net, ouverture et pression, pas de fermeture rigide ni de vidange appendiculaire obligatoire. |
| K0171 | Contenu C2119 dans C2078, interface C0156 et revêtement C2106–09/C2121, chorion C2111 → milieu extracellulaire C0116 | G05 / G03 / L03 | Détaille uniquement K0030 ; pas de seconde récupération d'eau. Séparer absorption nette d'eau et de solutés, mélange, sécrétion, pression et transit. Instancier les régions coliques et couches, ne pas déduire débit ni surface depuis la nomenclature. |
| K0172 | Contenu rectal de C2119 (C2095/C2102) ↔ jonction C2124 ↔ C2185 ↔ sortie C2135 ; C2131, C2133, releveur C2153/C2156 et hiatus C2161 en voisinage mécanique | G05 / G06 | Prolonge K0170 et la succession régionale, une seule sortie effective. Distinguer distension, angle C2123, pression, mouvement de paroi et passage. Aucune valeur de tonus ni commande simultanée imposée. |
| K0173 | Repères sacrés C0459/60 et voies C0446–50/C0452, C2177–79/C2180–84 et structures C2131/C2133/C2153 | G05 / G12 / G06 | Carte des dépendances possibles sensorielles et motrices autonomes et somatiques, distincte de la commande urinaire K0124/25. Variantes et communications à renseigner, aucune innervation exclusive ni conduction directe déduite. |
| K0174 | Repères artériels C1892/C2168–70 et territoire anorectal, plexus C2138/C2172 et voies de retour C1913 ou C2171/C2173/C2174, groupes lymphoïdes C2175/76 en contexte | G05 / G08 / G16 | Raffine K0162/63 et retour systémique pelvien sans ajouter une perfusion ou un shunt. Distinguer artères, veines, lymphatiques et réseau nerveux, pas de direction ou débit constant imposé au plexus. |

**État du registre après ces ajouts** : 2 185 fiches numérotées (89 initial, 198 aggregate, 1 898 deferred), 174 liaisons proposées, 45 preuves candidates déjà décrites dans la carte. Les rapprochements source par source, dossiers de preuves supplémentaires et dénominateurs de couverture doivent encore être consolidés ; ce total ne constitue pas un achèvement de J0. Aucun profil sain et aucun nouveau composant logiciel n'est qualifié. Aucune modification du moteur.

## 50. Dossiers de preuves candidates complémentaires

Ces 22 dossiers sont des références humaines et des contrats de comparaison à instruire, pas des preuves d'un résultat calculé. Pour chacun distinguer les protocoles, les observables, les limites d'âge et les droits des données. Les groupes et raccords cités indiquent le périmètre à examiner : ils ne signifient ni qualification d'un groupe ni couverture intégrale de la relation. Les références contextuelles sont précisées dans chaque fiche. Aucune valeur n'est une règle par défaut ou un seuil clinique.

| Identifiant et dossier | Groupe / alliance principal(e) | Raccords concernés |
|---|---|---|
| [V0046 · Commande centrale, stockage et événement de vidange](P01_V0046_COMMANDE_CENTRALE_VESSIE.md) | G12/G03 | K0123–K0125 |
| [V0047 · Filtration sanguine, pression lymphatique et propulsion : trois observables distinctes](P01_V0047_FILTRATION_ET_PROPULSION_LYMPHATIQUE.md) | G08/L03 | K0031/K0032/K0034 |
| [V0048 · Renouvellement des globules rouges : stock, maturation, signal et persistance](P01_V0048_RENOUVELLEMENT_ERYTHROCYTAIRE.md) | G10/L04 | K0038–K0040/K0043 |
| [V0049 · Transport sanguin et distribution : élimination rénale versus hépatique](P01_V0049_DISTRIBUTION_ELIMINATION_REIN_FOIE.md) | G16/L04 | K0025/K0093/K0094/K0011–K0014 |
| [V0050 · Cycle ovarien sain : distinguer repère de transition, morphologie, hormones et circulation locale](P01_V0050_CYCLE_OVARIEN_SAIN.md) | G14 | K0101/K0099 |
| [V0051 · Équilibre acide-base de l'adulte : réponse respiratoire, concentration sanguine et bilan rénal](P01_V0051_EQUILIBRE_ACIDE_BASE_ADULTE.md) | G04/L01 | K0019–K0021 |
| [V0052 · Connexions, écoulement oscillant et variations selon l'âge](P01_V0052_CAVITES_ET_PASSAGES_LCR.md) | G08/G12 | K0126/K0127 |
| [V0053 · Perfusion, échange d'eau et bilan net du LCR : ne pas confondre les trois](P01_V0053_PERFUSION_ECHANGE_EAU_LCR.md) | G08/G12 | K0126/K0127 |
| [V0054 · Recrutement régional des muscles de paroi](P01_V0054_RECRUTEMENT_MUSCULATURE_THORACIQUE.md) | G02/G06 | K0009/K0128/K0129 |
| [V0055 · Variation saine du thymus : architecture tissulaire, composition et renouvellement des lymphocytes T](P01_V0055_THYMUS_VARIATIONS_AGE.md) | G09/G10 | K0071 |
| [V0056, variation normale de l'épaisseur et de l'organisation du cartilage articulaire](P01_V0056_CARTILAGE_ARTICULAIRE_VARIATIONS_AGE.md) | G06 | K0104/K0105/K0109/K0110 |
| [V0057 — Sécrétion salivaire : débit, composition et variations saines d’âge](P01_V0057_SALIVATION_DEBIT_COMPOSITION_AGE.md) | G05/G12 | K0130–K0135 |
| [V0058 — Gustation saine : perception, discrimination et préférences au fil de l'âge](P01_V0058_GUSTATION_VARIATIONS_SAINES_AGE.md) | G13 | K0136 |
| [V0059, candidat de preuve — documents physiologiques et anatomiques à distinguer](P01_V0059_RELAIS_VISCEROSENSORIELS_ET_GUSTATIFS.md) | G12/G13 | K0140/K0141 |
| [V0060 — Réponse cérébrale à la dégustation, intensité, appréciation et variations saines d'âge](P01_V0060_IMAGERIE_GUSTATIVE_VARIATIONS_AGE.md) | G12/G13 | K0142/K0143 |
| [V0061 — Maturation des populations hypophysaires, niveaux de mesure et variation normale selon l'âge](P01_V0061_MATURATION_HYPOPHYSAIRE_ET_AGE.md) | G12/G15 | K0090/K0148/K0056/K0146 |
| [V0062 — Zonation corticosurrénalienne, maturation et sécrétion](P01_V0062_CORTICOSURRENALES_MATURATION_VIEILLISSEMENT.md) | G12 | K0057/K0151 |
| [V0063 — Pancréas exocrine : maturation, débit et composition des sécrétions](P01_V0063_PANCREAS_EXOCRINE_DEBIT_MATURATION.md) | G05 | K0027/K0154/K0155 |
| [V0064 — Bile : volume stocké, renouvellement, coordination digestive et variations saines d'âge](P01_V0064_VOLUME_ET_RENOUVELLEMENT_BILIAIRE.md) | G05 | K0026/K0156/K0157 |
| [V0065 — Apports sanguins hépatiques, drainage et zonation humaine](P01_V0065_PERFUSION_HEPATIQUE_ET_ZONATION.md) | G05/G16/G08 | K0025/K0093/K0158 |
| [V0066 — Adaptation de la circulation digestive à l'alimentation, selon l'âge](P01_V0066_CIRCULATION_MESENTERIQUE_ET_REPAS.md) | G05/G16 | K0162/K0163 |
| [V0067 — Remplissage, vidange gastrique, passage pylorique et variations physiologiques d'âge](P01_V0067_VIDANGE_GASTRIQUE_VARIATIONS_AGE.md) | G05 | K0166/K0167/K0022/K0165 |

**Décompte documentaire courant : 2 185 C, 174 K, 67 V candidates.** Aucun profil d'âge ni groupe qualifié. Les matrices de suivi des références anatomiques, histologiques, de développement et des variations saines restent à compléter et à contrôler. J0 reste ouvert.

## 51. Plans de contrôle numérotés et rapprochements de nomenclature

Voir le [contrôle consolidé de périmètre](P01_MATRICE_PERIMETRE_J0.md), les [rapprochements détaillés](P01_RAPPROCHEMENTS_J0.tsv) et les [raccords cardiaques du chapitre H3.09](P01_RAPPROCHEMENT_TH08_CARDIAQUE_H309.tsv). Les plans de revue [TA2](P01_PLAN_REVUE_TA2_J0.tsv), [TH08](P01_PLAN_REVUE_TH08_J0.tsv), [TNA](P01_PLAN_REVUE_TNA2017_J0.tsv) et [TE2](P01_PLAN_REVUE_TE2_J0.tsv) répartissent les positions en lots de contrôle, pas en itérations de développement. [Concordances TNA](P01_RAPPROCHEMENT_TNA2017_J0.tsv). [Groupes et alliances](P01_PLAN_REVUE_FONCTIONNELLE_J0.tsv), [dossiers de variation saine](P01_PLAN_REVUE_AGE_J0.tsv). Tous ces statuts sont à instruire ou revoir ; aucun profil n'est qualifié. Les dénominateurs documentaires ne constituent pas une mesure de la V1.

Les [dossiers de sources et limites des raccords](P01_DOSSIERS_SOURCES_RACCORDS_J0.md) complètent les 174 relations proposées par des références et limites anatomiques et expérimentales, sans ajouter de preuve qualifiée.

## 52. Épiderme, derme et hypoderme — microstructure et interfaces

[43 fiches C2186–C2228](P01_REGISTRE_J0_EPIDERME_DERME_HYPODERME.tsv) distinctes des 25 repères de barrières déjà présents. Références [TH08 folio 118](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0118.jpg) et [folio 119](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0119.jpg), [TA2 partie V, p. PDF 58](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=58). Les 59 lignes (39 du folio 118, 20 du folio 119 jusqu'à la rubrique des annexes) ont reçu une disposition explicite, 57 avec C et 2 rubriques sans C. Les 25 premiers repères pilaires du folio 119 et les folios suivants ne sont pas couverts par cette tranche. Le code H3.15.00.0.00004 imprimé f118 demeure un renvoi externe non résolu ; C2203 est une proposition conditionnelle fondée sur le contexte tactile et des observations humaines, non une correction du référentiel. Ne pas l'assimiler au code H3.12.00.1.01023 ni au renvoi oculaire discordant H3.12.02.6.01023 du folio 111. C2212 porte deux contextes régionaux de terminaison libre distincts.

| ID | Chaîne ou interaction | Groupe / alliance | Limite de représentation |
|---|---|---|---|
| K0175 | C0211/C2189 et C1069 ; C2188/C2190, C2187/C2194, C0214/C2198, C2186/C2201 vers C0222 ; C2193/C2200, C2195/C2196/C2199 distincts | G09 | Raffinement de K0045 : distinguer repères de différenciation, états des cellules, jonctions, organisation lipidique et sortie superficielle. Les couches C0212 et C0214 ne sont pas additionnées à leurs parties ; présence de C0213 selon territoire. Pas de cinétique ni flux de renouvellement imposé. |
| K0176 | Territoires artériels C2215/C2216 ↔ boucles C2214 dans C0208 ↔ territoires veineux C2217–C2219/C2225 ; C0218/C0158 et drainage C2220/C2226/C2227 | G08 / G09 / G07 | Raffinement topologique de K0046/K0031–K0034 : distinguer perfusion dermique, compartiment interstitiel et retour lymphatique, sans créer un lit sanguin dans l'épiderme ni doubler les flux génériques. C2227 occurrence régionale à contrôler ; pas de débit, capacité thermique ou drainage dérivés de l'anatomie. |
| K0177 | Territoire C0206, complexe tactile C2202 avec C2203/C2204, voies libres C2212 et plexus locaux C2221/C2222/C2228 | G13 / G12 / G09 | Raccord topologique candidat : distinguer cellule tactile, terminaison associée, autres terminaisons libres et réseaux de trajet. Les marqueurs et la densité de fibres ne démontrent ni modalité exclusive, ni seuil, ni transmission nerveuse quantifiée. Identité précise du renvoi H3.15.00.0.00004 à instruire. |

**Références humaines indépendantes (candidates, sans nouvelle V)** :

- [PMID 30240698](https://pubmed.ncbi.nlm.nih.gov/30240698/) : observation tridimensionnelle ultrastructurale de kératinocytes épidermiques humains, distinguant le réseau trans-Golgi et les granules lamellaires à différents stades. Ne pas déduire une cinétique de sécrétion des seules formes. [PMID 8781218](https://pubmed.ncbi.nlm.nih.gov/8781218/) : comparaison épiderme reconstruit et natif, différences d'adhérence et de desquamation ; modèle in vitro non substitut de l'organisme sain. [PMID 2455000](https://pubmed.ncbi.nlm.nih.gov/2455000/) : enveloppes cornifiées de couches superficielles et profondes, distinguer composition, maturation et taux de renouvellement.
- [PMID 1415956](https://pubmed.ncbi.nlm.nih.gov/1415956/) : marqueur immunohistologique et distribution des cellules de Merkel selon région et âge fœtal/adulte ; les localisations et densités ne sont ni mesures de sensibilité ni une preuve de filiation. [PMID 1720659](https://pubmed.ncbi.nlm.nih.gov/1720659/) : double marquage de cellules et fibres en peau fœtale ; topographie, pas de transmission enregistrée. [PMID 10197064](https://pubmed.ncbi.nlm.nih.gov/10197064/) : fibres épidermiques humaines adultes, terminaison libre et complexe associé distincts ; rôles fonctionnels multiples possibles, pas d'identité mécanique imposée.
- [PMID 2273573](https://pubmed.ncbi.nlm.nih.gov/2273573/) : reconstructions de morphologie de mélanocytes en peau normale ; [PMID 1681642](https://pubmed.ncbi.nlm.nih.gov/1681642/) : 116 mélanocytes et 77 cellules de Langerhans observés, cellules et non personnes ; hypothèses de transfert pigmentaire à différencier de sa mesure. [PMID 121546](https://pubmed.ncbi.nlm.nih.gov/121546/) propose six stades morphologiques, tandis que TH08 en distingue quatre : conserver provenance et définitions, ne pas inventer d'équivalence ou de transition. 
- [PMID 3530311](https://pubmed.ncbi.nlm.nih.gov/3530311/) : immunomarquage ultrastructural des cellules de Langerhans de peau humaine normale. [PMID 7798619](https://pubmed.ncbi.nlm.nih.gov/7798619/) décrit un seul individu sain dont les cellules n'avaient pas de granules de Birbeck malgré des marqueurs et tests fonctionnels conservés : ce repère n'est donc pas une condition nécessaire universelle de la cellule. Ne pas attribuer à tout dendrocyte les mêmes marqueurs ou fonctions.
- [PMID 9329009](https://pubmed.ncbi.nlm.nih.gov/9329009/) : microanatomie et corrélation des biopsies cutanées, réseaux et boucles ; pas de mesure simultanée de tous les débits. [PMID 2205282](https://pubmed.ncbi.nlm.nih.gov/2205282/) : visualisation de vaisseaux lymphatiques sur peau excisée et distendue, méthode non mesure d'un drainage vivant. [PMID 31776824](https://pubmed.ncbi.nlm.nih.gov/31776824/) : imagerie de prélèvements adipeux humains, vaisseaux initiaux non retrouvés dans les échantillons sous-cutanés alors que présents dans le tissu viscéral ; distinction avec le réseau cutané de TH08, ne pas postuler un réseau uniforme dans la graisse. La présence, les territoires et la sélection des prélèvements exigent contrôle.

Les dossiers V0011–V0013 restent des candidats de contrôle de barrière, sudation et bilan. Aucun mécanisme, modèle de tissu, profil sain ou résultat clinique qualifié par cette nouvelle tranche. **État courant : 2 228 C (89 initial, 198 aggregate, 1 941 deferred), 177 K, 67 V candidates**, 87 registres C. 57 nouvelles lignes TH08 reliées ; dénominateur TA2 inchangé.

## 53. Annexes pilaires : fibre, follicule, cycles et unité pilosébacée (24 décembre, 01 h Paris)

[Registre C2229–C2287](P01_REGISTRE_J0_ANNEXES_PILAIRES.tsv) : 59 nouvelles fiches proposées, dont sept occurrences régionales TA2. Sources relues : [TH08 f119](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0119.jpg), [f120](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0120.jpg), [TA2 partie 5 p301](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=58). La fibre est distinguée de l'organe vivant C0219 (TH08 .01034). Les types et territoires pileux n'imposent ni présence, ni densité, ni âge ; C2147 reste une occurrence périanale distincte. La cuticule de la fibre et celle de sa gaine sont deux repères. La papille folliculaire n'est pas la papille du derme C2213 ; distinguer matrice, cellules pigmentaires, capillaires, gaine conjonctive, interfaces et canal. Le synonyme de couche compagnon imprimé à .01030 reste à examiner. Les catégories primaire/secondaire ne sont pas des phases temporelles et la phase télogène ne suffit pas à décrire toute la dynamique de chute. L'unité pilosébacée n'ajoute pas un volume ou un stock à ses composants : la glande associée est une occurrence de C0221. Le renvoi H3.16.00.3.01043 imprimé f121 reste non résolu, avec un rapprochement par libellé et non par identité de code.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0178 | C2249/C2253 ↔ C2250/C2251/C2252 → C2246/C2236 ; C2254/C2258/C2259 ; C2278–C2280 | G09 / G08 | Cartographier la différenciation et le renouvellement pilaires : papille et lit vasculaire, matrice et pigmentation, production de fibre et cycle de l'organe sont des variables distinctes. Ni durée universelle, ni transition forcée ; séparer croissance, involution, repos et chute. |
| K0179 | C2266/C2267 ↔ C2221/C2222 ; C2268 ↔ C0219/C2259 et C0207 | G09 / G13 / G12 / G07 | Distinguer afférence périfolliculaire et commande effectrice du muscle lisse ; déplacement de la tige, densité des terminaisons et piloérection observée ne mesurent pas la même chose. Insertions variables ; aucun gain nerveux, force ni effet thermique imposé. |
| K0180 | C2269 : C0219, C2270/C2271/C2272/C2273 → C2274 → C2262/C2264 → C0222 ; C2275 frontière | G09 | Topologie de l'unité pilosébacée : distinguer renouvellement cellulaire, contenu sécrétoire, canal et sortie. Un ensemble anatomique ne crée pas un second stock et la présence de cellules vacuolisées ne fournit pas un taux de sécrétion. |

Références indépendantes à instruire, sans nouveau dossier V ni validation :
- [PMID 21070465](https://pubmed.ncbi.nlm.nih.gov/21070465/) : mesures morphométriques sur prélèvements occipitaux de 29 personnes, marqueur CK15 ; pas de généralisation des dimensions aux autres territoires ou phases. [PMID 16981909](https://pubmed.ncbi.nlm.nih.gov/16981909/) : marquages CD34 et CK15 aux différentes phases, localisations non interchangeables. [PMID 7490481](https://pubmed.ncbi.nlm.nih.gov/7490481/) : bourrelet fœtal étudié par immunomarquage, non preuve de cinétique chez l'adulte.
- [PMID 18819890](https://pubmed.ncbi.nlm.nih.gov/18819890/) : suivi de follicules isolés en culture, modifications papille/matrice, ne pas appliquer à une trajectoire in vivo. [PMID 1528891](https://pubmed.ncbi.nlm.nih.gov/1528891/) : culture de peau du scalp, croissance de fibre et incorporation cellulaire distinctes. [PMID 2094744](https://pubmed.ncbi.nlm.nih.gov/2094744/) : coculture papille et épithélium, pas de détermination univoque du signal in vivo.
- [PMID 25065943](https://pubmed.ncbi.nlm.nih.gov/25065943/) : phototrichogrammes mensuels pendant un an chez 41 personnes sans alopécie ; variabilité saisonnière du scalp, pas de durée universelle du cycle individuel. [PMID 7756156](https://pubmed.ncbi.nlm.nih.gov/7756156/) et [PMID 10899998](https://pubmed.ncbi.nlm.nih.gov/10899998/) : observation longue et automate folliculaire d'une série masculine de dix sujets incluant alopécie ; cohortes potentiellement communes, ne pas en faire deux validations ni une norme saine de vieillissement. Droits sur modèles et données non vérifiés, aucun import.
- [PMID 8151129](https://pubmed.ncbi.nlm.nih.gov/8151129/) : terminaisons périfolliculaires et cellules Merkel sur scalp adulte ; morphologie non mesure de signal. [PMID 7654571](https://pubmed.ncbi.nlm.nih.gov/7654571/) et [PMID 11966699](https://pubmed.ncbi.nlm.nih.gov/11966699/) : insertions musculaires variables selon duvet facial ou cheveu terminal. [PMID 22868966](https://pubmed.ncbi.nlm.nih.gov/22868966/) : 22 adultes sains 24–48 ans, quantification de piloérection directe et réflexe locale sur avant-bras. Ce n'est pas une mesure de force myocytaire, du bilan thermique corporel ou une référence à tous âges.

**État courant : 2 287 C (89 initial, 198 aggregate, 2 000 deferred), 180 K, 67 V candidates**, 88 registres, aucun profil sain ni fonction qualifiés. Source de nomenclature ≠ preuve du modèle. La prochaine tranche porte sur les régions de l'ongle, puis les autres glandes ; distinguer les couches et voies de sortie sans duplication.

## 54. Unité unguéale : croissance, attache et barrière (24 décembre, 01 h 30 Paris)

[Registre C2288–C2319](P01_REGISTRE_J0_UNITE_UNGUEALE.tsv) : 32 nouvelles fiches, sources relues [TH08 f120](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0120.jpg), [f121](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0121.jpg), [TA2 partie 5 p301–302](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=58). Les trois couches de la plaque ne sont pas trois organes, le lit n'est pas la matrice. La racine, les bords, les replis et les zones de contact sont des repères topographiques, sans quantité de tissu additionnelle. Le perionyx TA2 7071 reçoit des références contextuelles : sa portée exacte reste à instruire et ne constitue pas un nouveau stock. Le renvoi H3.16.00.3.02012 inscrit dans la matrice est conservé comme tel (C2316) : le code H3.12.00.3.02012 de la couche épineuse du lit C2299 n'est pas son remplacement. La note 138 décrit un attachement conjonctif vers le périoste, elle n'est pas un code supplémentaire. Les appellations éponychium/cuticule et dorsal/proximal, ventral/distal requièrent un arbitrage selon les observations ; ne pas postuler d'égalité entre épithélium vivant et produit corné.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0181 | C2307/C2308/C2309, C2310/C2316/C2312/C2313 → C2289/C2290–C2292 ; C2296/C2297/C2298/C2299 distincts | G09 | Distinguer différenciation et production de plaque, déplacement longitudinal, modification d'épaisseur et adhérence au lit. La contribution biologique précise du lit à la plaque est à arbitrer ; ne pas déduire une production de cellules d'une mesure d'épaisseur. |
| K0182 | C2289/C2292 ↔ C2296/C2300/C2301/C2302 ↔ C0915 ; C2303/C2304/C2305/C2317–C2319 et C2294 | G09 / G06 | Rapport du lit et de ses attaches avec le périoste digital, guidage de la plaque et frontière distale. Modéliser ancrage et déplacement relatif comme variables distinctes ; établir les correspondances par doigt ou orteil et les contraintes mécaniques indépendamment des nomenclatures. |
| K0183 | C2289/C2290–C2292 ↔ C2294/C2295/C2319 ↔ milieu extérieur C0222 | G09 / G03 | Barrière régionale : distinguer sorption d'eau par la plaque, transport net et étanchéité des limites entre plaque et peau. La mesure ex vivo de sorption ou perméabilité ne donne pas une perte hydrique corporelle. |

Références indépendantes à instruire, sans nouveau dossier V ni validation :
- [PMID 15327543](https://pubmed.ncbi.nlm.nih.gov/15327543/) : immunohistochimie du complexe unguéal humain adulte, distribution régionale des kératines et zone de transition. Ne pas imposer une correspondance bijective entre couches matricielles et couches de plaque. [PMID 10976860](https://pubmed.ncbi.nlm.nih.gov/10976860/) : microdiffraction, orientations de kératine des trois couches ; pas de loi de rigidité ni mesure de déplacement. La partie pathologique n'est pas une référence saine.
- [PMID 8471510](https://pubmed.ncbi.nlm.nih.gov/8471510/) : épaisseur mesurée sur 20 grands ongles de pied retirés après traumatisme ; interprétation d'une contribution du lit. [PMID 8763429](https://pubmed.ncbi.nlm.nih.gov/8763429/) : 12 grands ongles, comptes cellulaires et épaisseur aux mêmes positions ; l'épaisseur augmente au-delà de la lunule sans hausse correspondante du nombre de cellules. Ces mesures ne tranchent pas à elles seules la production locale de cellules, leur forme ou le mouvement de la plaque, ni une proportion universelle. [PMID 10597925](https://pubmed.ncbi.nlm.nih.gov/10597925/) : coupes de 19 extrémités digitales pour la géométrie matricielle ; aucun taux de croissance associé.
- [PMID 19744178](https://pubmed.ncbi.nlm.nih.gov/19744178/) : suivi de marques chez 22 jeunes adultes sains, main et pied séparés, différences entre doigts et orteils ; pas de normalité à tous âges. [PMID 8759193](https://pubmed.ncbi.nlm.nih.gov/8759193/) : cinq volontaires sains, suivi volumétrique d'indentations jusqu'à 20 semaines ; mesure différente de la translation d'une marque. [PMID 8123571](https://pubmed.ncbi.nlm.nih.gov/8123571/) : variations d'épaisseur avec l'âge sur grands ongles de pied prélevés après traumatisme ; épaisseur et vitesse ne sont pas interchangeables, cohorte non qualifiée par profil. Données longitudinales pédiatriques, âgées et comparables encore à obtenir.
- [PMID 31107704](https://pubmed.ncbi.nlm.nih.gov/31107704/) : coloration de réseaux élastiques à l'extrémité phalangienne et distinctions anatomiques ; pas de forces d'ancrage mesurées. [PMID 17342263](https://pubmed.ncbi.nlm.nih.gov/17342263/) : isothermes de sorption de l'ongle humain distinctes du cheveu ; [PMID 7462680](https://pubmed.ncbi.nlm.nih.gov/7462680/) : cellule de diffusion de plaque isolée, pas de mesure de la barrière périunguéale in vivo. Ne pas généraliser à la peau ni au débit de perte hydrique du corps.

**État courant : 2 319 C (89 initial, 198 aggregate, 2 032 deferred), 183 K, 67 V candidates**, 89 registres. Les variables de croissance, attache, matière et barrière restent des propositions sans qualification fonctionnelle ou saine. Prochain périmètre : glandes cutanées des f121–122, en évitant les doublons C0220/C0221 et C2270.

## 55. Glandes cutanées et sorties distinctes (24 décembre, 02 h Paris)

[Registre C2320–C2339](P01_REGISTRE_J0_GLANDES_CUTANEES.tsv), 20 nouvelles C. Sources : [TH08 f121](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0121.jpg), [f122](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0122.jpg), [f42](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0042.jpg) et [TA2 partie 5 p302](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=59). Le mode apocrine C1146 n'est pas la glande C2320 ; glandes eccrines C0220 et sébacées C0221 réemployées. Les cellules claires et denses imprimées pour les deux types ne sont pas des populations interchangeables ni des preuves de fonction. Le canal d'évacuation et le tubule producteur sont distincts. Les sébocytes, leur produit et leurs états de différenciation ne représentent pas des stocks superposés ; C2270/C2271/C2274 restent l'occurrence pilaire. H3.04.01.0.00011 désigne la glande labiale au f42 ; les deux renvois sur f121 et f122 sont conservés dans une seule ligne d'inventaire composite, avec C2338 générique libre et C2339 labiale contextualisée. La glande aréolaire reste à détailler. Aucune extrapolation de distribution, nombre, diamètre ou loi de sécrétion.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0184 | C0218/C0158 ↔ C2327/C2328/C2329/C2330/C2331 → C2332 → C2333 → C0222 | G09 / G07 / G03 | Eccrine : distinguer génération du fluide, transport ionique du canal, émission puis évaporation. La concentration à la surface ne détermine pas à elle seule chaque flux. Connecter V0013 et K0047 sans doubler les pertes passives. |
| K0185 | C2320/C2321/C2322/C2323/C2324/C2325 → C2326 ; C0219/C2262 et surface selon territoire | G09 | Topologie apocrine régionale, repères cellulaires imprimés à confronter à la morphologie. Ne pas importer les fonctions, débits et bilans thermiques eccrines ; déterminer le débouché réel par site. C1146 désigne un mode de sécrétion, non une glande. |
| K0186 | C0221/C2334/C2335 → C2336 → C2337 ; C2270–C2275/C2262 ou C2338/C2339 ; C1150 | G09 / G05 | Séparer renouvellement des sébocytes, libération holocrine, conduit et accumulation superficielle. Les glandes libres ne transitent pas nécessairement par un follicule. Mesurer par territoire ; lipides épidermiques, excrétion sébacée, et quantité récupérée en surface sont distincts. |

Références : [PMID 7325127](https://pubmed.ncbi.nlm.nih.gov/7325127/) jonctions de segments eccrines isolés ; [PMID 6273784](https://pubmed.ncbi.nlm.nih.gov/6273784/) fonctions de sécrétion et réabsorption dans des préparations humaines perfusées, non mesure d'une perte hydrique du corps. [PMID 18653750](https://pubmed.ncbi.nlm.nih.gov/18653750/) dix sujets, exercice en environnement chaud répété cinq jours, estimations de sécrétion et réabsorption sodées, non comptage de transports individuels ; [PMID 17600161](https://pubmed.ncbi.nlm.nih.gov/17600161/) acclimatation et relation concentration/débit (auteurs en commun possibles, ne pas additionner). [PMID 33576542](https://pubmed.ncbi.nlm.nih.gov/33576542/) reconstruction cutanée tridimensionnelle de jeunes et âgés, profondeur de la glande et épaisseur dermique ≠ fonction mesurée. [PMID 17535227](https://pubmed.ncbi.nlm.nih.gov/17535227/) et [PMID 16651982](https://pubmed.ncbi.nlm.nih.gov/16651982/) histologie axillaire, marqueurs et controverse sur catégorie intermédiaire ; résultats régionaux, pas absence universelle. [PMID 2355141](https://pubmed.ncbi.nlm.nih.gov/2355141/) immunomarquage lysozyme apocrine, ne prouve ni transport ni action bactéricides in vivo. [PMID 6943138](https://pubmed.ncbi.nlm.nih.gov/6943138/) anatomie et ultrastructure des glandes libres labiales, pas norme de sécrétion.

| Preuve candidate | Groupe principal | Liaisons |
|---|---|---|
| [V0068 — sécrétion sébacée et âge](P01_V0068_SEBUM_VARIATIONS_AGE.md) | G09 | K0186/K0180 |

**État courant : 2 339 C (89 initial, 198 aggregate, 2 052 deferred), 186 K, 68 V candidates**, 90 registres. Aucune qualification d'âge ou fonction. Prochaine tranche : mammaire f122 ; puis TA2 hypoderme/mammaire encore non détaillés. 

## 56. Unité mammaire et état de lactation (24 décembre, 02 h 30 Paris)

[Registre C2340–C2372](P01_REGISTRE_J0_MAMMAIRE.tsv), 33 nouvelles fiches. [TH08 f122](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0122.jpg), [TA2 partie 5 p302–303](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=59). Ensemble, organe, enveloppes, parenchyme et conduits sont distingués ; pas de volume additionnel d'un agrégat. Lobule et TDLU ne sont pas automatiquement interchangeables. L'alvéole sécrétrice et sa population sont conditionnelles à l'état physiologique ; aucune structure ou phase n'est imposée à un âge, sexe ou statut de lactation. Le sinus lactifère C2357 est une notion anatomique à arbitrer : échographie de 21 femmes en lactation (PMID 15960763) ne retrouve pas les dilatations typiques ; ne pas créer un réservoir obligatoire. Les voies sensorielle et motrice et les signaux sécrétoires restent distincts. La glande aréolaire n'est pas systématiquement une glande libre sébacée ; le renvoi f122 H3.04.01.0.00011 reçoit C2361/C2362 contextuels sans effacer C2338/C2339. Variantes accessoires C2371/C2372 conservées, jamais instanciées par défaut.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0187 | C2344/C2345/C2346/C2348/C2349 ; C2350/C2351 → C2354/C2353/C2355 → C2360 ; C2357 question distincte | G14 / G09 | Cartographie de production, stock luminal, transfert et sortie lactée. Distinguer organisation tissulaire, cellule, contenu et débit. Les sinus nommés ne constituent pas des réservoirs obligatoires ; pas d'architecture fixe de canaux ni capacité universelle. |
| K0188 | C2356/C2365/C2364 ↔ voies afférentes à instruire ↔ C1504/C1505, C1539/C1540, C0240/C0241 ; C1577/C1568 → cible C2349/C2352 ; C2358/C2359 distincts | G14 / G12 / G13 | Raccord neuroendocrine candidat : distinguer signal sensoriel, réponse hypophysaire, sécrétion cellulaire et contraction myoépithéliale, effet mécanique papillaire et émission. Ne pas imposer trajet exclusif, seuil, délai, synchronie entre lobules ou hormone dosée à partir d'un débit. |
| K0189 | C2341/C2342/C2343/C2347/C2369 ↔ C2344/C2363 ; contexte C2226/C2227 et réseaux veineux/lymphatiques régionaux à instruire | G14 / G08 / G09 / G06 | Distinguer soutien, perfusion, interstitium et drainage lymphatique ; ni compartiment lacté ni lymphe n'est un retour veineux. Raccords régionaux variables, pas de voie de drainage unique imposée. |
| K0190 | C2361/C2362/C2368 et C2338 (renvoi générique), C2356/C2360 distincts | G14 / G09 | Région aréolaire : distinguer relief, territoire épithélial, glandes locales et orifices de lait. Les glandes libres de l'autre territoire C2339 sont une référence et non des instances ajoutées à l'aréole. Aucune quantité ou composition d'excrétion déduite. |

Les réseaux mammaires restent à raccorder aux vaisseaux régionaux avec preuve : [PMID 17146159](https://pubmed.ncbi.nlm.nih.gov/17146159/) un cadavre féminin de 20 ans, D2-40, densité et distribution distinctes des données injectées ; [PMID 18043970](https://pubmed.ncbi.nlm.nih.gov/18043970/) 24 seins de 14 cadavres (5 hommes,9 femmes), trajets variables, pas un débit de drainage ; [PMID 16184819](https://pubmed.ncbi.nlm.nih.gov/16184819/) cartographie superficielle de 24 cadavres féminins, et [PMID 16047922](https://pubmed.ncbi.nlm.nih.gov/16047922/) 19 cadavres, auteurs et méthode possiblement communs. Ne pas transformer une injection colorée en mesure in vivo ou une voie dominante en voie obligatoire. [PMID 21364409](https://pubmed.ncbi.nlm.nih.gov/21364409/) injection veineuse sur 16 échantillons cadavériques féminins, distingue réseaux de drainage veineux, pas lymphatique.

| Preuve candidate | Groupes | Liaisons |
|---|---|---|
| [V0069 — unité mammaire et états sains](P01_V0069_MAMMAIRE_LACTATION_ET_ETATS_SAINS.md) | G14/G12 | K0187/K0188 |

**État courant : 2 372 C (89 initial, 198 aggregate, 2 085 deferred), 190 K, 69 V candidates**, 91 registres. TH08 H3.12 a désormais 187 lignes avec C et trois catégories non reliées à C (périmètre du tégument, annexes, glandes cutanées). Ce décompte ne signifie ni arbitrage de tous les renvois, ni qualification du fonctionnement. Prochain périmètre : distinguer les couches et territoires hypodermiques TA2 7083–7096 et les repères cutanés de relief, articuler les liens déjà contextuels.

## 57. Reliefs cutanés et topologie sous-cutanée régionale (24 décembre, 03 h Paris)

[Registre C2373–C2388](P01_REGISTRE_J0_TEGUMENT_REGIONS.tsv), 16 nouvelles fiches, et références TA2:7084/7085 ajoutées aux fiches C2223/C2224 existantes. [TA2 partie 5 p301–303, notes 999–1000](https://cdn.dal.ca/content/dam/dalhousie/pdf/library/FIPAT/TA2/FIPAT-TA2-Part-5.pdf#page=58). 18 positions déjà reliées à C par contexte reçoivent un ancrage plus spécifique, sans augmentation de couverture brute. Les reliefs ne sont pas des organes et les lignes de clivage ne sont pas des canaux. La note 999 précise l'hétérogénéité régionale des couches : aucune n'est présente partout. Les occurrences des couches graisseuses, musculaires et fibreuses ne sont donc pas systématiques. La couche membraneuse est à distinguer du muscle ou du revêtement ; le tissu conjonctif lâche n'est pas forcément un espace libre. Le compartiment périnéal est potentiel et limité par des plans anatomiques (note 1000), non un volume liquidien initial. Les repères Camper, Scarpa et Colles décrivent des instances ou plans locaux et non trois copies supplémentaires du sous-cutané.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0191 | C2373/C2374/C2375/C2376 ↔ C0206/C0207/C2213 ; C2202/C2204 et C2212 distincts | G09 / G06 / G13 | Distinguer relief cutané, orientation, déformation locale et signal afférent. Un repère de crête ne donne ni pression ni activation neuronale ; pas de loi de friction uniforme. |
| K0192 | C0210/C2223/C2224/C2377/C2378/C2379/C2380/C2381 ; C2382/C2383/C2384 ; C2225–C2227 et C0155 | G09 / G06 / G08 / G05 / G07 | Topologie de sous-cutané régionale, attaches et compartiments de tissu. Les couches sont conditionnelles ; pas de canal ouvert, second stock graisseux, loi de chaleur ou de contrainte déduite d'une membrane. |
| K0193 | C2385/C2386/C2387 ↔ C2384 ; contexte C2148/C2157/C2163 et C2380 | G09 / G06 / G08 | Frontières et continuités topographiques candidates, espace périnéal potentiel distinct de la masse tissulaire, du corps périnéal et des voies d'excrétion. Ne pas imposer une communication liquidienne libre au repos. |
| K0194 | C2388 ↔ C0205/C0210/C2232 ; C2225/C2228 et plans galea/sous-galea/péricrâne à raccorder | G09 / G06 / G08 / G13 | Région composite de scalp ; séparer relief de peau, follicules, fixations et feuillets profonds. Raccords vasculaires et nerveux régionaux à vérifier ; aucune rigidité ni voie privilégiée imposée. |

**Références indépendantes et portée.** [PMID 3602174](https://pubmed.ncbi.nlm.nih.gov/3602174/) 8 cadavres frais et 10 embaumés, dissection/CT : organisation des cloisons et compartiments graisseux régionaux, pas de coefficient de transport. [PMID 21212951](https://pubmed.ncbi.nlm.nih.gov/21212951/) 10 cadavres frais, anatomie macroscopique et microscopique abdominale, différence entre les deux couches adipeuses et la membrane, avec variation des épaisseurs ; pas de loi d'adulte extrapolable. [PMID 17061033](https://pubmed.ncbi.nlm.nih.gov/17061033/) six cadavres, membrane retrouvée dans les régions disséquées, parfois plusieurs feuillets ; écho de confirmation, ne l'étendre ni à tout site ni à toute personne. [PMID 35994352](https://pubmed.ncbi.nlm.nih.gov/35994352/) échographie de 10 volontaires sur 73 points dans 11 régions : différences de nombre et d'épaisseur des couches ; 730 images ne sont pas 730 individus. [PMID 9105365](https://pubmed.ncbi.nlm.nih.gov/9105365/) 27 préparations cadavériques et imagerie de 13 volontaires sains, données locales de structure et vascularisation de la membrane abdominale, ni flux ni mécanique globale. [PMID 20351502](https://pubmed.ncbi.nlm.nih.gov/20351502/) injection/CT dans cinq cadavres masculins, comparaison ultérieure de cas pathologiques : preuve de continuité possible sous contrainte, non circulation libre, non mesure saine ni validation chez les femmes. [PMID 7415877](https://pubmed.ncbi.nlm.nih.gov/7415877/) dissection sous-cutanée de trois femmes adultes, septa périnéaux distincts ; pas de modèle dynamique ni norme d'âge.

Reliefs : [PMID 6711837](https://pubmed.ncbi.nlm.nih.gov/6711837/) microscopie électronique après séparation tissulaire : topographie dermique en relation avec l'empreinte, méthode destructrice et non mesure de signal tactile. [PMID 41342686](https://pubmed.ncbi.nlm.nih.gov/41342686/) déformation sous-surface lors de stimulations tactiles, et [PMID 19907707](https://pubmed.ncbi.nlm.nih.gov/19907707/) modulation de la friction au balayage, non enregistrement direct de toute réponse neuronale. [PMID 19525427](https://pubmed.ncbi.nlm.nih.gov/19525427/) friction sur verre acrylique sec : réduction de surface de contact par les empreintes, ne pas postuler un gain universel de friction. [PMID 25455608](https://pubmed.ncbi.nlm.nih.gov/25455608/) traction de 33 échantillons dorsaux issus d'un cadavre frais, orientations par rapport aux lignes de clivage : différences mécaniques, pas 33 donneurs ni courbe de déformation physiologique vivante. [PMID 11049177](https://pubmed.ncbi.nlm.nih.gov/11049177/) anisotropie d'un signal optique in vivo, distincte d'une force mesurée.

Scalp : [PMID 1290148](https://pubmed.ncbi.nlm.nih.gov/1290148/) 48 cadavres injectés, organisation sous-aponévrotique et régions temporales distinctes ; [PMID 2008459](https://pubmed.ncbi.nlm.nih.gov/2008459/) histologie et dissection, terminologie sous-galéale différente (trois feuillets décrits, ne pas résoudre par simple égalité de noms) ; [PMID 8141539](https://pubmed.ncbi.nlm.nih.gov/8141539/) 11 dissections bilatérales, relations topographiques avec vaisseaux. Pas de cinétique circulatoire ou mécanique saine mesurée par ces dissections. Toutes ces preuves sont documentaires, aucune preuve candidate d'âge nouvelle n'est déclarée. Le grain fonctionnel exact des régions et leur variation saine restent à instruire.

**État courant : 2 388 C (89 initial, 198 aggregate, 2 101 deferred), 194 K, 69 V candidates**, 92 registres. TA2 Ch16 70/74, quatre rubriques classées sans fiche ; TH08 H3.12 187/190, trois rubriques non reliées. Ni le chapitre ni J0 ne sont qualifiés fonctionnellement. Suite : revenir aux tâches TA2/TH08 de tissus et structures encore non rapprochés, en commençant par les composants et mécanismes intracellulaires.

## 58. Cytologie transversale : cellule, classes et limite membranaire (24 décembre, 03 h 30 Paris)

[Registre C2389–C2452](P01_REGISTRE_J0_CYTOLOGIE_CELLULE_MEMBRANE.tsv) : 64 fiches de grains distincts, source [TH08 folio 1](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0001.jpg) et [folio 2](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0002.jpg). La famille A16 est employée comme cadre transversal pour les repères génériques, non comme un nouveau tissu. Cellules germinales et catégories embryonnaires restent reliées aux domaines A14/A15. Les groupes G/L indiquent des contextes à examiner et non une présence obligatoire de chaque structure dans toutes les cellules.

Les termes conceptuels, les catégories de classification et les descripteurs de forme ne doivent pas créer des stocks ou populations supplémentaires. La note 1 distingue l'aspect hyaloplasmique lié à la résolution de l'image du cytosol, dont le sens morphologique est différent d'une fraction biochimique séparée. Le code .0.00016 et .0.00017 pointe vers le même descripteur de nombre de noyaux, synonymie à arbitrer ; ces libellés ne sont pas effacés. Les deux codes de membrane .0.00011 et .1.00001 sont reliés à C2399. La rubrique des spécialisations superficielles .1.01001 est un rattachement contextuel au même repère. Les faces E/P exposées en microscopie après fracture ne sont pas les surfaces externe/interne vivantes ; les profils de contraste et empreintes sont des observations de méthode, pas des quantités de molécules. Les classes de cellules souches et progénitrices sont distinguées selon portée et provenance ; TH08 2008 emploie une terminologie historique pour les catégories embryonnaires. Ne pas inférer qu'une cellule dite artificielle est une iPSC, ni considérer les états de développement comme une chaîne de fourches imposée.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0195 | C2389/C2391/C2392/C2396 ; C2399 ↔ C2401/C2402 et C0116/C0117 | G03 / G05 / G08 / G09 | Compartiments génériques et frontière ; pas de deuxième volume, protoplasme ou organites comme stock additionnel. Séparer contenu soluble, molécules et fraction de préparation ; déterminer unités et flux localisés. |
| K0196 | C2399/C2435/C2436/C2445/C2400 ; C2438/C2443/C2441 observations distinctes ; C0160/C2045/C1082 | G09 / G08 / G05 / G06 | Une surface réelle est distincte du plan exposé par fracture. Les couches de contraste et la distribution des particules ne suffisent pas à déterminer la composition, le transport ou la résistance mécanique. Spécialiser le glycocalyx et les jonctions par tissu. |
| K0197 | C2391/C2403/C2404/C2405/C2406/C2407/C2408/C2409 ; instance C0766 | G09 / G10 / G06 / G15 | Séparer nombre de cellules, nombre de noyaux et contenu en ADN, continuité cytoplasmique et état sans noyau. Les classes ne décrivent ni une transition universelle ni une réduction de viabilité ; voies et périodes à documenter par lignée. |
| K0198 | C2412/C2413/C2414/C2415/C2416/C2417 ; populations locales C2047/C2051/C2052 et C0185 | G09 / G10 / G15 / G14 | Raccord de classification et de provenance ; distinction maintien d'une population et production de descendants. Aucun ordre total ni taux de transition imposé entre classes de la nomenclature. Les anciens termes expérimentaux embryonnaires ne sont pas assimilés automatiquement aux classes actuelles. |
| K0199 | C2399/C2446/C2447/C2448/C2449/C2450/C2451/C2452 ; instance C1622 | G09 / G06 | Forme, adhérence, motilité et dynamique moléculaire demeurent des observables distincts. Aucune loi de déplacement ou voie d'activation attribuée à une géométrie seule. |

**Contrôles bibliographiques.** [PMID 35549404](https://pubmed.ncbi.nlm.nih.gov/35549404/) Tabula Sapiens, près d'un demi-million de cellules de 24 tissus et organes, plus de 400 types annotés : atlas d'expression et de différences tissulaires, pas de trajectoire temporelle continue ni de référence unique pour le cycle de vie. [PMID 42685689](https://pubmed.ncbi.nlm.nih.gov/42685689/) extension récente du même programme, plusieurs organes de mêmes donneurs, facteurs de transcription et signatures de sénescence ; expression observée n'est pas activité causale, et les données de la même série ne constituent pas une validation indépendante. [PMID 19489031](https://pubmed.ncbi.nlm.nih.gov/19489031/) empreintes clonales mitochondriales sur épithéliums humains, lignées inférées ; [PMID 27308359](https://pubmed.ncbi.nlm.nih.gov/27308359/) mutations somatiques et modèle mathématique des cryptes humaines, non observation continue de chaque division. [PMID 29748033](https://pubmed.ncbi.nlm.nih.gov/29748033/) traces clonales sur cryptes colorectales à travers l'âge adulte, distinction perte/remplacement et maintien ; [PMID 40661387](https://pubmed.ncbi.nlm.nih.gov/40661387/) comparaison homme/souris avec 65 biopsies coliques humaines, différences d'activité et de diversité clonale selon âge et espèce. Ne pas extrapoler à d'autres tissus, ni importer de paramètres ou données. 

[PMID 19043811](https://pubmed.ncbi.nlm.nih.gov/19043811/) observation directe en culture d'érythroblastes humains : sortie du noyau et séparation complète ne sont pas le même événement ; [PMID 3651612](https://pubmed.ncbi.nlm.nih.gov/3651612/) suivi temporel en culture de lignées érythroblastiques, taille et rapport nucléaire évoluent, non norme générale. [PMID 20828558](https://pubmed.ncbi.nlm.nih.gov/20828558/) isolation et mesure de ploïdie des noyaux cardiaques, marqueurs et limites de l'estimation du renouvellement ; [PMID 19342590](https://pubmed.ncbi.nlm.nih.gov/19342590/) et [PMID 26073943](https://pubmed.ncbi.nlm.nih.gov/26073943/) datation isotopique humaine, mêmes auteurs/méthode en partie, dynamique de populations et non compte exact de divisions individuelles. Ne pas transposer les résultats entre tous tissus ou confondre nombre de noyaux et nombre de cellules.

Membrane : [PMID 413458](https://pubmed.ncbi.nlm.nih.gov/413458/) préparation/fixation d'érythrocytes humains modifiant la distribution d'images de particules ; [PMID 16586489](https://pubmed.ncbi.nlm.nih.gov/16586489/) érythrocytes humains en écoulement artificiel puis cryofixation rapide, topologie mesurée sous conditions spécifiques ; [PMID 639819](https://pubmed.ncbi.nlm.nih.gov/639819/) vésicules lipidiques avec protéines de membrane isolées, apparence en fracture distincte d'une identification de toutes les particules d'une cellule entière. [PMID 18799629](https://pubmed.ncbi.nlm.nih.gov/18799629/) observations microscopiques de cellules en migration, liens entre actine et géométries filopodiales/lamellipodiales ; ne pas assimiler ces préparations à la cinétique de chaque cellule humaine in vivo. Aucune loi d'activation, de transport, de cycle, ni preuve V nouvelle n'est déduite.

**État courant : 2 452 C (89 initial, 198 aggregate, 2165 deferred), 199 K, 69 V candidates**, 93 registres. 67 références traitées, avec les doublons conceptuels/contextes indiqués ; choix A_REVOIR maintenus. Les organites et mécanismes intracellulaires détaillés sont encore ouverts. Prochaine tranche : TH08 f3–4, spécialisations superficielles et contacts cellulaires, puis cytoplasme et noyau.

## 59. Cytologie transversale : spécialisations ciliaires, jonctions et descripteurs du noyau (24 décembre, 04 h Paris)

[Registre C2453–C2530](P01_REGISTRE_J0_CYTOLOGIE_CILS_JONCTIONS_NOYAU.tsv), 78 fiches supplémentaires ; [TH08 folio 3](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0003.jpg), [folio 4](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0004.jpg). 81 références traitées dont 80 nouvellement liées. La bordure de microvillosités .1.01012 réemploie C1138 et les contextes C0134/C2121. La rubrique .0.00012 réimprimée f3 renvoie au même C2400 que .0.00012 f1 ; son libellé générique est élargi explicitement aux contacts cellulaires pour distinguer intercellulaire, cellule-matrice et cas particuliers. Le noyau .2.00001 est la rubrique du repère C2391, pas un second noyau. Aucun nouvel organe du seul fait d'une catégorie de nomenclature.

La note 8 décrit le repère de bordure de microvillosités, pas une microvillosité individuelle. Le stéréocil n'est pas assimilé à un axonème. La note 9 traite d'un cil isolé souvent dépourvu de paire centrale ; distinguer nombre de cils, architecture et motilité. La paire centrale .01019 est parenthésée dans la source ; présence conditionnelle. Un bras de dynéine n'est pas une molécule unique, une famille protéique n'est pas un nombre d'assemblages. La note 10 précise l'autodesmosome en tant que contact de deux régions membranaires d'une même cellule, pas une jonction entre voisins. Le noyau multisegmenté n'est pas une cellule multinucléée ; morphologies associées à des altérations restent des repères descriptifs sans pathologie instanciée.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0200 | C2455/C1138/C1139/C0134/C2121 ; C2456/C1102 ; C2457/C1085/C0227 | G03 / G05 / G02 / G09 / G13 / G14 | Raccord de surface, séparer microvillosité, bordure de plusieurs microvillosités, stéréocil et cil axonémal. Les fonctions de transport de solutés, mécanotransduction ou flux de mucus ne dérivent pas d'une forme commune. |
| K0201 | C2457/C2458/C2459/C2460/C2461/C2462/C2463/C2464/C2465/C2466/C2467/C2468/C2469 ; C2470/C2471/C2472/C2473 ; C2474/C2475/C2476 | G02 / G09 / G13 / G14 / G15 | Architecture, nombre et classes de motilité distincts, distinguer corps basal et axonème ; éléments conditionnels. Ne pas imposer architecture centrale, fréquence de battement, flux ou synchronisation. Comparaisons des territoires et de ciliogenèse nécessaires. |
| K0202 | C2400/C2477/C2483/C2484 ; C2478/C2488/C2490/C2491/C2492/C2503 ; C0577/C0578/C2193/C2200 | G01 / G03 / G05 / G08 / G09 / G06 | Étanchéité locale, adhérence et résistance mécanique distinctes ; structure, marqueur et perméabilité mesurée non équivalents. Le complexe jonctionnel est un assemblage de contacts, non un débit additionnel. |
| K0203 | C2499/C2500/C2501/C2502 ; C0576 et autres territoires à instruire | G01 / G09 / G12 | Raccord entre canaux assemblés, sous-unités et contacts intercellulaires ; distinguer électrotonie, transfert moléculaire et conduction tissulaire, pas de conductance unique déduite d'un marquage. |
| K0204 | C2504/C2505/C2507/C2509/C2510/C2512 ; C1061/C1082/C0217 | G09 / G06 | Ancrage cellule-matrice distinct de la jonction intercellulaire. L'autodesmosome relie deux régions de membrane d'une même cellule, pas un voisin ; pas de géométrie d'adhérence ou force par défaut. |
| K0205 | C2391/C2403/C2404/C2405/C2406 ; C2521/C2528/C0774/C0831 ; C2514/C2519/C2520/C2526 | G09 / G10 | Les formes, altérations, lobes et segments du noyau sont observables conditionnels ; distinguer état morphologique, contenu en ADN et nombre de noyaux. Aucun contour isolé ne démontre une lignée, une transition ou cause de mort cellulaire. |

**Contrôles bibliographiques.** [PMID 22936404](https://pubmed.ncbi.nlm.nih.gov/22936404/) tomogrammes de cils respiratoires de trois volontaires sains, six coupes transversales et neuf longitudinales ; différence de structures avec le comparateur algal, pas de fréquence de battement mesurée. [PMID 3156880](https://pubmed.ncbi.nlm.nih.gov/3156880/) dix hommes sains, coupes ultrastructurales de cils respiratoires et flagelles spermatiques des mêmes personnes ; variabilité structurale, pas équivalence fonctionnelle ou deux cohortes indépendantes. [PMID 3697548](https://pubmed.ncbi.nlm.nih.gov/3697548/) observations de la partie apicale des cils respiratoires, structure de coiffage distincte des mesures de transport. [PMID 19107608](https://pubmed.ncbi.nlm.nih.gov/19107608/) cils primaires de cellules sécrétrices de la trompe humaine, microtubules sans bras de dynéine ni liens de nexine dans ces observations ; ne pas généraliser à tous cils solitaires. [PMID 2800672](https://pubmed.ncbi.nlm.nih.gov/2800672/) observations de neurones corticaux humains, cils solitaires 9+0 ; [PMID 920963](https://pubmed.ncbi.nlm.nih.gov/920963/) cils primaires cardiaques humains aux stades embryonnaire et adulte, non preuve de mécanisme identique. [PMID 1155803](https://pubmed.ncbi.nlm.nih.gov/1155803/) géométrie des cils rénaux humain et rat selon niveau axial ; rôle proposé, pas une mesure de mouvement. [PMID 8117445](https://pubmed.ncbi.nlm.nih.gov/8117445/) ciliogenèse de cellules bronchiques humaines en culture, pas une durée applicable à tous épithéliums in vivo. [PMID 18332216](https://pubmed.ncbi.nlm.nih.gov/18332216/) localisation et déplacement de composants de signalisation dans des cellules souches humaines en culture ; non preuve d'une trajectoire normale du développement entier.

Jonctions : [PMID 14714553](https://pubmed.ncbi.nlm.nih.gov/14714553/) marquage ultrastructural des kératinocytes épidermiques, localisation et composition distinctes entre contacts adhérents et desmosomes ; pas de force mesurée. [PMID 6173981](https://pubmed.ncbi.nlm.nih.gov/6173981/) dimensions de desmosomes et hémidesmosomes sur coupes de peau humaine normale ; non mesure de leur résistance. [PMID 15926049](https://pubmed.ncbi.nlm.nih.gov/15926049/) six jeunes adultes sains, comparaison biopsies de peau et muqueuse orale kératinisée, expression et immunomarquage différentes, ne pas généraliser une composition de peau. [PMID 20955201](https://pubmed.ncbi.nlm.nih.gov/20955201/) distribution cornéodesmosomale et essai de passage de traceur sur couche cornée isolée ; non loi de perméabilité universelle. [PMID 21672033](https://pubmed.ncbi.nlm.nih.gov/21672033/) structures de type jonction serrée et marquage de l'épiderme adulte, selon méthode ; pas simple assimilation aux jonctions de toutes les couches vivantes. [PMID 8394786](https://pubmed.ncbi.nlm.nih.gov/8394786/) mesures de surface de marquage connexine 43 dans échantillons myocardiques humains, groupe sain de référence distinct des groupes pathologiques ; mesure structurale, non courant mesuré. [PMID 11455618](https://pubmed.ncbi.nlm.nih.gov/11455618/) coexistence de plusieurs connexines dans les plaques du myomètre humain à terme ; un marquage ne détermine pas la composition de chaque canal ni son ouverture. [PMID 11685536](https://pubmed.ncbi.nlm.nih.gov/11685536/) topographie de chromatine de granulocytes humains, lobes reliés par des filaments d'ADN, projections et analyses 3D ; non conversion automatique de segmentation en nombre de noyaux ni état de maturation. Les mécanismes de mort et la structure nucléaire détaillée restent à instruire dans les prochaines tranches. 

**État courant : 2530 C (89 initial, 198 aggregate, 2243 deferred), 205 K, 69 V candidates**, 94 registres. H1 f1–4 : 148 lignes documentaires sur deux lots désormais avec C (147 codes distincts, car .0.00012 est répété aux folios 1 et 3). Les familles et contextes ne fixent pas les cinétiques. Aucune qualification d'âge ou fonction, aucun code.

## 60. Cytologie transversale : noyau, chromatine, nucléole, centrosome et enveloppe mitochondriale (24 décembre, 04 h 30 Paris)

[Registre C2531–C2593](P01_REGISTRE_J0_CYTOLOGIE_NOYAU_ORGANITES.tsv), 63 fiches supplémentaires ; [TH08 folio 5](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0005.jpg), [folio 6](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0006.jpg). 69 lignes documentaires désormais rattachées, dont cinq reprises du cytoplasme C2392–C2396 et la rubrique organites/inclusions qui réemploie C2397/C2398. Le triplet H1.00.01.1.01028 repris f6 se rapporte au contexte centriolaire C2582, distinct de C2471 corps basal f3 ; ne pas doubler une instance par changement de fonction. 

Note 11 : l'enveloppe nucléaire est un ensemble complexe, non une membrane unique. Note 12 : les termes historiques du complexe du pore doivent être confrontés à la structure moléculaire actuelle ; le « bouchon » central est un repère de densité observée, non un composant invariant. Notes 13–14 : le chromatosome correspond au contexte de l'histone H1 associée ; différentes définitions du nucléosome incluent ou non l'ADN de liaison, donc annoncer le périmètre au lieu d'imposer la synonymie. Note 15 : les taches de marquage interchromatiniennes ne sont pas les granules isolés. Notes 16–17 : le corps enroulé désigne historiquement le corps de Cajal ; le nom de PML ne signifie pas maladie dans une cellule normale. Ici la chromatine est un assemblage, ni la séquence génétique elle-même, ni l'expression mesurée d'un gène. La suite doit cartographier les mécanismes de transcription, traduction, régulation, interaction, métabolisme et dynamique selon les références, sans prétendre les déduire d'une description morphologique.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0206 | C2391/C2551 ↔ C2531/C2532/C2533/C2534/C2535/C2536/C2541/C2538/C2545/C2548 ↔ C2396 | G09 / G05 | Frontière nucléaire et passage sélectif distincts de leur géométrie ; distinguer canal, assemblage de protéines et densité centrale observée. Ne pas imposer transport libre, diamètre fixe ni flux à partir de nomenclature. |
| K0207 | C2552/C2554/C2555/C2556/C2558/C2560/C2561/C2562/C2559 ; C2568 | G09 | Organisation chromatinienne et régulation de l'expression à instruire selon séquence, isoformes, état, accessibilité et dynamique ; pas d'activation ou d'extinction binaire déduite de condensation. Un assemblage ne crée pas une copie supplémentaire d'ADN ou d'histones. |
| K0208 | C2551/C2563/C2564/C2565/C2566/C2567/C2569 | G09 | Organisation nucléaire sans membrane, distinction entre granule, domaine et catégorie de corps ; échanges de molécules, état et temps de résidence à mesurer. Aucun volume constant ou production déduite du marquage. |
| K0209 | C2570/C2573/C2575/C2574/C2576/C2577/C2578/C2579 ↔ C2554/C2551 ; sortie ribosomale à instruire | G09 / G05 | Distinguer présence du locus, signal de coloration, synthèse et maturation des ARN ribosomaux, assemblage et sortie. Un marquage de région n'atteste pas l'activité ; ne pas imposer géométrie, nombre de centres ni cadence. |
| K0210 | C2580/C2581/C2582/C2583/C2584/C2585/C2586 ↔ C2470/C2471/C2476 | G09 / G06 / G15 | Assembler les niveaux entre centrosome, centriole, triplet, matrice et corps basal conditionnel. Ne pas imposer une paire ou un cycle universel, ni compter un centriole et son rôle basal comme deux objets lorsqu'il s'agit de la même instance. |
| K0211 | C2587/C2588/C2589/C2590/C2591/C2592/C2593 ↔ C2392/C2396 ; matrice mitochondriale et échanges à instruire | G01 / G05 / G07 / G09 | Enveloppe et limites doivent être topologiquement distinctes de la crête et de l'espace intermédiaire. Cartographier raccords et flux par frontière, sans assimiler proximité à fusion, surface à débit, ou présence de mitochondrie à consommation d'oxygène imposée. |

**Contrôles bibliographiques.** [PMID 22632834](https://pubmed.ncbi.nlm.nih.gov/22632834/) tomographie cryogénique de fibroblastes humains et structures sous-tomographiques moyennées, passages latéraux suggérés mais pas flux mesurés ; [PMID 26416747](https://pubmed.ncbi.nlm.nih.gov/26416747/) architecture humaine in situ combinée à spectrométrie et modélisation, ne pas assimiler chaque densité TH08 à une sous-unité moderne ni transformer un diamètre en débit. [PMID 33238161](https://pubmed.ncbi.nlm.nih.gov/33238161/) trois isoformes humaines de H1 dans des chromatosomes reconstitués, conformation de l'ADN de liaison variable ; [PMID 33432055](https://pubmed.ncbi.nlm.nih.gov/33432055/) structure et propriétés de chromatosome humain reconstitué par cryo-EM/SAXS, distinction assemblage et cœur. [PMID 24763583](https://pubmed.ncbi.nlm.nih.gov/24763583/) fibres reconstituées, organisation sous conditions déterminées ; [PMID 42399220](https://pubmed.ncbi.nlm.nih.gov/42399220/) imagerie in situ de chromatine à la périphérie du noyau de cellules humaines primaires, arrangements et chemins de liaison en partie inférés, différents des fibres régulières ; ne pas imposer une fibre rigide uniforme. Les structures et états n'établissent ni activité d'un gène ni causalité d'une transition.

[PMID 24127217](https://pubmed.ncbi.nlm.nih.gov/24127217/) atlas de localisations protéiques dans corps nucléaires par microscopie, distinct d'une concentration, d'une dynamique ou d'un rôle démontré pour toutes les protéines ; [PMID 11134083](https://pubmed.ncbi.nlm.nih.gov/11134083/) séries temporelles de 63 noyaux de lignée HeLa avec marquage de coiline, mouvements et contacts, pas norme de tissu normal in vivo. [PMID 43112841](https://pubmed.ncbi.nlm.nih.gov/43112841/) imagerie dynamique simultanée de corps sans membrane d'une lignée HeLa modifiée pour observation ; distinction contacts transitoires/stables et hypothèses de transfert moléculaire, non donnée saine de population. 

Nucléole : [PMID 3224211](https://pubmed.ncbi.nlm.nih.gov/3224211/) reconstruction des composants dans les cellules de Sertoli humaines, géométrie locale ; [PMID 2156723](https://pubmed.ncbi.nlm.nih.gov/2156723/) hybridation et incorporation d'uridine en lymphocytes humains, localisation et synthèse distinguées ; [PMID 7696977](https://pubmed.ncbi.nlm.nih.gov/7696977/) analyse quantitative du marquage dans les Sertoli, frontière centre/composant dense privilégiée dans ce protocole ; [PMID 7689575](https://pubmed.ncbi.nlm.nih.gov/7689575/) localisation ADN/ARN différente selon méthode, ne pas confondre présence moléculaire et transcription. [PMID 31540874](https://pubmed.ncbi.nlm.nih.gov/31540874/) architecture et tri des pré-ARNr dans des cellules humaines en culture : mécanismes à confronter à d'autres tissus et états, ne pas utiliser la géométrie de culture comme norme de l'organisme. 

Centrosome : [PMID 20339347](https://pubmed.ncbi.nlm.nih.gov/20339347/) cryotomographie de centrosomes isolés de lymphoblastes humains, étapes structurales de procentriole, non observation complète du cycle cellulaire in vivo ; [PMID 18837435](https://pubmed.ncbi.nlm.nih.gov/18837435/) tomographie de centrioles isolés de la lignée lymphoblastique KE37, géométrie des appendices. [PMID 7438223](https://pubmed.ncbi.nlm.nih.gov/7438223/) comparaison d'ultrastructure de cultures humaines et autres mammifères, ne pas appliquer à tous stades et espèces. 

Mitochondries : [PMID 15103741](https://pubmed.ncbi.nlm.nih.gov/15103741/) tomographie de cellules de Leydig humaines, connexions entre crêtes et membrane interne, contacts membranaires, pas de mesure de potentiel ; [PMID 17703594](https://pubmed.ncbi.nlm.nih.gov/17703594/) microscopie 3D de tissus humains, diversité de formes et raccords de crêtes, effet de préparation à considérer ; [PMID 31455826](https://pubmed.ncbi.nlm.nih.gov/31455826/) imagerie STED en cellules humaines cultivées avec marquage protéique, dynamique des crêtes, non mesure absolue du flux d'ATP. Aucun jeu de paramètres importé, aucune preuve d'âge nouvelle. 

**État courant : 2593 C (89 initial, 198 aggregate, 2306 deferred), 211 K, 69 V candidates**, 95 registres. H1 f1–6 : 217 lignes de nomenclature reliées, codes répétés préservés et non comptés deux fois comme termes uniques. Les structures, les états, les catégories de classement et les observations ne sont pas des preuves de fonction. J0 reste ouvert.

## 61. Cytologie transversale : énergie, traduction, réticulum, Golgi et trafic des organites (24 décembre, 05 h Paris)

[Registre C2594–C2659](P01_REGISTRE_J0_CYTOLOGIE_ORGANITES_ET_TRAFIC.tsv), 66 fiches supplémentaires ; [TH08 folio 7](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0007.jpg), [folio 8](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0008.jpg). 65 lignes consolidées de source traitées, avec les deux mentions ARNm .01024 f7 (contextes mitochondrial et polysomal distincts, C2603/C2625) et les deux impressions .01059 f8 de même rubrique lysosome (un seul repère C2639). Les notes 18–19 distinguent ouverture de crête, particule ATP synthase, tête/tige/base ; ce ne sont ni flux ni stœchiométrie déterminés par le nom historique. La note 20 décrit les lamelles annelées à pores, non preuve d'une fonction identique à l'enveloppe nucléaire. Les notes 21–23 signalent des termes historiques de compartiments de digestion ; ne pas en construire une succession obligatoire. Note 24 distingue le cœur cristallin d'urate oxydase non primate, à ne pas attribuer à la matrice peroxysomale humaine.

**Discordance de source repérée** : [f29](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0029.jpg) imprime H1.00.01.3.01013 pour le filament mince (C0553), or ce code désigne la membrane mitochondriale interne f6 (C2592). [f30](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0030.jpg) imprime H2.00.01.3.01013 pour le filament mince. Les deux chaînes sont maintenant conservées dans C0553 et l'ancienne ligne composite 29;30 est annotée, sans modifier silencieusement le dénominateur documentaire historique. Séparer cette ancienne ligne lors de la révision du relevé H2, ne pas assimiler les structures ni choisir un code corrigé sans relire le repère cytologique réel.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0212 | C2592/C2593/C2594/C2595/C2600/C2590 ; C2596/C2597/C2598/C2599 | G01 / G05 / G07 / G09 | Crête, lumière, matrice et liaison topologique ; séparer gradient électrochimique, conversion énergétique et croissance ou réorganisation membranaire. Les domaines de l'ATP synthase constituent une machine, pas quatre flux ou paramètres indépendants. Aucun débit d'ATP dérivé de la structure. |
| K0213 | C2601/C2603/C2602 ↔ C2600/C2592 ; C2625/C2621/C2622/C2623/C2624 ↔ C2396 ; C2570/C2579 et C2615 | G05 / G09 | Deux systèmes de traduction et contenus ARN localisés. Distinguer expression nucléaire, transfert, transcrit mitochondrial, assemblage de ribosomes, traduction, quantité produite et localisation. La répétition du code ARNm ne rend pas les transcrits interchangeables. Pas de cinétique ou règle d'activation déduite. |
| K0214 | C2606/C2607/C2614/C2615/C2617/C2618/C2619 ↔ C2532 ; C0547/C0579 | G01 / G02 / G05 / G06 / G09 | Membrane, lumière, domaines spécialisés et système endomembranaire connectés selon contexte. Distinguer capacité de stockage du calcium, transport et synthèse ; ne pas appliquer un réseau musculaire au réticulum général. |
| K0215 | C2616 : C2606 → intermédiaire à instruire → C2628/C2629/C2630/C2631/C2632/C2633/C2634 ; C2636/C2638/C2637 retour/tri distincts | G05 / G09 | Cartographie des origines et destinations candidates, ne pas dicter que tout cargo suit une chaîne unique ni que tous porteurs ont la même géométrie. Distinguer modification du cargo, transfert, retour de membrane et comptage de contenu. |
| K0216 | C2640/C2643 ↔ C2641/C2639/C2644/C2645 ; C2646/C2647/C2648/C2649/C2650/C2651/C2652/C2653 | G05 / G09 / G10 | Livraison d'enzymes, fusion, dégradation et recyclage doivent être distingués des états observés et accumulations. Étiquettes anciennes primaire/secondaire/tertiaire ne sont pas un ordre obligatoire. Pas de flux de dégradation ni d'âge déduit de taille ou lipofuscine. |
| K0217 | C2654/C2655/C2656 ↔ C2396/C2621 ; contacts avec C2587 et C2606 à instruire | G05 / G09 | Frontière d'importation et métabolisme peroxysomal distincts de la digestion lysosomale et de la transformation mitochondriale. Aucun cœur cristallin d'urate oxydase imposé chez l'humain, ni débit oxydatif déduit d'un repère. |
| K0218 | C2634/C2636 → C2657/C2658/C2659 ↔ C2399/C2401 ; retour et puits distincts | G05 / G09 / G12 / G14 | Séparer transport, ancrage, fusion, ouverture du pore, quantité effectivement libérée et récupération de membrane. Constitutif ne signifie pas constant, régulé non plus un mécanisme unique. Raccorder aux instances glandulaires et nerveuses sans dupliquer leurs stocks. |

**Contrôles bibliographiques.** [PMID 37244256](https://pubmed.ncbi.nlm.nih.gov/37244256/) cryo-EM d'ATP synthase humaine, plusieurs conformations instantanées ; pas de fréquence de rotation ou débit dans un tissu. [PMID 33359711](https://pubmed.ncbi.nlm.nih.gov/33359711/) observation de mécanismes d'assemblage mitochondriale et localisation, préparations de cellules perturbées distinctes des profils sains. [PMID 25838379](https://pubmed.ncbi.nlm.nih.gov/25838379/) structure du mitoribosome humain ; [PMID 28867615](https://pubmed.ncbi.nlm.nih.gov/28867615/) tomographie sur mitochondries isolées, association variable avec membrane interne ; [PMID 32812867](https://pubmed.ncbi.nlm.nih.gov/32812867/) états structuraux de traduction mitochondriale distincts, mécanisme proposé, pas cadence globale. [PMID 25901680](https://pubmed.ncbi.nlm.nih.gov/25901680/) structure du ribosome humain 80S ; [PMID 20797628](https://pubmed.ncbi.nlm.nih.gov/20797628/) tomographie de polysomes en cellules humaines intactes, organisation non aléatoire ; [PMID 25957688](https://pubmed.ncbi.nlm.nih.gov/25957688/) instantanés de polysomes humains ex vivo, plusieurs états, non trajectoire temporelle individuelle. [PMID 38844527](https://pubmed.ncbi.nlm.nih.gov/38844527/) structure haute résolution du 80S humain et modifications d'ARNr confirmées par spectrométrie, distinguer variations chimiques, interactions et taux de synthèse.

Réticulum et Golgi : [PMID 19494040](https://pubmed.ncbi.nlm.nih.gov/19494040/) imagerie du réseau endoplasmique de cellules mammifères en division, géométrie variable selon état ; [PMID 27789813](https://pubmed.ncbi.nlm.nih.gov/27789813/) formes de réseaux tubulaires denses révélées par résolution plus fine dans préparations de cellules animales, non norme humaine. [PMID 16531996](https://pubmed.ncbi.nlm.nih.gov/16531996/) tomographie et marquage COPII de HepG2, plusieurs formes de porteurs, non mesure d'une cellule hépatique saine in vivo ; [PMID 42162283](https://pubmed.ncbi.nlm.nih.gov/42162283/) cryotomographie in situ de cellules humaines non perturbées par médicaments ou surexpression, organisation régionale COPII/COPI et compartiment intermédiaire, ne pas confondre sites de formation et cargo transporté. [PMID 22406856](https://pubmed.ncbi.nlm.nih.gov/22406856/) observation de cargos synchronisés expérimentalement, non vitesse basale universelle ; [PMID 30605680](https://pubmed.ncbi.nlm.nih.gov/30605680/) profils protéomiques de porteurs reconstitués, composition distincte de cadence de trafic.

Dégradation et échanges : [PMID 34846303](https://pubmed.ncbi.nlm.nih.gov/34846303/) suivi de maturation d'endosomes en cellules de mammifères, dont humaines, sous dispositif expérimental, séparer le recrutement de marqueurs et la conversion de compartiment. [PMID 25216107](https://pubmed.ncbi.nlm.nih.gov/25216107/) perturbation de LYST en lignées humaines, taille et nombre modifiés sans changement attesté du pH ou contenu enzymatique global ; ne pas transformer une morphologie en flux catabolique. [PMID 35977096](https://pubmed.ncbi.nlm.nih.gov/35977096/) complexes d'importation peroxysomaux humains purifiés et reconstitués en membrane artificielle, passage dans ce dispositif distinct d'un flux in vivo ; aucun paramètre importé. [PMID 18390794](https://pubmed.ncbi.nlm.nih.gov/18390794/) cellules bêta de donneurs non diabétiques : capacitance et libération d'insuline sont des observables distincts ; [PMID 18795319](https://pubmed.ncbi.nlm.nih.gov/18795319/) observations unitaires de fusion et d'ouverture de pores dans cellules bêta humaines, confirmation d'imagerie sur lignée murine, non équivalence des méthodes/espèces ; [PMID 16505221](https://pubmed.ncbi.nlm.nih.gov/16505221/) imagerie cellules bêta humaines et de rat, libération de contenu hétérogène, ne pas assimiler ouverture du pore à totalité du cargo. Aucune preuve V dédiée aux âges ajoutée.

**État courant : 2659 C (89 initial, 198 aggregate, 2372 deferred), 218 K, 69 V candidates**, 96 registres. H1 f1–8 : 282 lignes documentaires avec C. Les catégories et liaisons sont des propositions traçables, pas des modèles d'organite implémentés. J0 reste ouvert.

## 62. Cytologie transversale : endocytose, sécrétion, réserves et cytosquelette (24 décembre, 05 h 30 Paris)

[Registre C2660–C2724](P01_REGISTRE_J0_CYTOLOGIE_ENDOCYTOSE_STOCKS_CYTOSQUELETTE.tsv), 65 fiches supplémentaires ; [TH08 folio 9](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0009.jpg), [folio 10](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0010.jpg). 72 lignes documentaires liées. Trois reprises f9 des états d'organites définis f8 (endosome tardif, hétérophagolysosome et autophagolysosome) sont reliées à C2641/C2650/C2647 ; le corps résiduel f10 au repère C2651, sans identifier toutes les inclusions à cet état ; les renvois cilium, flagellum et fibre de tension aux fiches C2457/C2475/C2509. Le texte du renvoi flagelle indique p73 ; le rapprochement avec f3 est par libellé, ne pas effacer l'autre référence. Les notes 25–27 distinguent descripteur granulaire, membrane, composition de contenu et transfert entre compartiments. Une vésicule ou granule nommé ne présume ni membrane pour tout granule, ni contenu physiologique unique.

**Renvois musculaires discordants, suite** : H1.00.01.3.01102 désigne l'endosome f9, non la caveola C0560 du renvoi imprimé f29. Caveola est H1.00.01.3.01099 au f9 (C2679), contexte générique. H1.00.01.3.02013 au f10 désigne le microfilament actinique (C2719), non le code erroné du myofilament mince f29/f30 déjà annoté. C0553 et C0560 conservent leurs chaînes imprimées originales, les deux rapprochements cytologiques désormais explicités dans les fiches et tables, sans identité de grain. La séparation de l'ancienne ligne composite f29;30 demeure à effectuer au contrôle général.

Caveosome .01100 : maintenir le terme de TH08, mais ne pas créer un organite autonome par défaut. Exosome : l'origine endosomale doit être établie, le seul marquage ou diamètre d'une vésicule extracellulaire ne suffit pas. Les états des stocks (fer, glycogène, lipides) et leur représentation structurale sont distincts : chaque quantité est comptée une seule fois dans le bilan. Les classes de granules alpha/bêta/gamma restent des descriptions à vérifier selon tissu et méthode, pas des classes de quantité préassignées. Le cytosquelette distingue filaments, protéines non assemblées, moteurs et réseaux, sans imposer une cinétique ou une force.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0219 | C2660/C2657/C2658/C2659 ; C1585/C1267/C1271/C1702/C2007/C2351 | G05 / G09 / G12 / G14 | Catégories de porteurs de sécrétion et contenu, spécialiser selon cellule et territoire. Distinguer quantité dans le granule, libération, accès au milieu et activité de l'agent sécrété ; le granule au sens optique ne démontre pas à lui seul une membrane. |
| K0220 | C2399/C2667/C2668/C2669/C2670/C2671/C2672/C2673 ; C2676/C2677/C2678/C2679/C2680 ↔ C2682/C2683/C2641 | G03 / G05 / G08 / G09 / G10 / G12 | Distinguer capture, internalisation effective, transport, tri et sortie. Un revêtement ou domaine membranaire n'est pas un flux et une caveola n'est pas un endosome ; cavéosome historique non instancié par défaut. Maintenir topologie, récepteurs et quantité de cargo séparés. |
| K0221 | C2685/C2686/C2687 ↔ C2682/C2684/C2639/C2688/C2689/C2690/C2647/C2650/C2651 | G05 / G09 / G10 / G12 | Compartiments de tri, fusion, libération et traitement des contenus. Une vésicule intraluminale ne devient pas automatiquement extracellulaire ; distinguer origine d'exosome et simple marqueur. Phagosome/autophagosome distincts du produit de fusion et du résidu. |
| K0222 | C2692 ↔ C2396 ; C2693/C2694 ↔ C2606/C2626/C2639 | G05 / G09 | Proteasome et dégradation lysosomale distincts ; séparer mécanisme, substrat et produits. Pour une vésicule, tracer la quantité de cargo de l'origine à la destination sans ajouter un second stock du même contenu. |
| K0223 | C2695/C2696/C2697/C2698/C2700/C2704 ↔ C2205/C0197/C0153/C0154/C0155 | G05 / G06 / G09 / G10 | Inclusions et structures de stockage : l'organisation locale n'ajoute pas une réserve au bilan global. Distinguer nombre, taille, quantité chimique, et taux de renouvellement ; ne pas déduire composition de contraste, ni âge ou pathologie d'un granule. |
| K0224 | C2709/C2710/C2711/C2716/C2717/C2718 ↔ C2580/C2461/C2468 ; C2719/C2721/C2723/C2724/C2509/C0552/C0553/C2192 | G01 / G02 / G05 / G06 / G09 / G12 / G15 | Réseaux, unités moléculaires, moteurs et assemblages spécialisés distincts. Aucune direction, force, vitesse ou occupation universelle déduite d'un nom ; distinguer transport/couplage mécanique du contrôle contractile régional. |

**Contrôles bibliographiques.** [PMID 22863004](https://pubmed.ncbi.nlm.nih.gov/22863004/) imagerie vivante d'arrivées de composants de manteau clathrine/AP2, distinction formation et succès de l'internalisation. [PMID 19809571](https://pubmed.ncbi.nlm.nih.gov/19809571/) différences de dynamique des puits/plaque clathrine et de participation du réseau d'actine, ne pas appliquer un modèle unique à toutes cellules. [PMID 20485680](https://pubmed.ncbi.nlm.nih.gov/20485680/) imagerie de lignées humaines et autres mammifères après perturbation d'AP2, non norme saine. [PMID 17585564](https://pubmed.ncbi.nlm.nih.gov/17585564/) cellules endothéliales humaines et murines cultivées sous perturbation, marqueurs de caveola et d'endosome, pas preuve de flux basal ; [PMID 21041450](https://pubmed.ncbi.nlm.nih.gov/21041450/) auteurs réexaminent leur propre concept de cavéosome en cellules CV1 : compartiments endosomaux tardifs modifiés par surexpression, non organite indépendant démontré chez l'humain. [PMID 32350252](https://pubmed.ncbi.nlm.nih.gov/32350252/) rapporteur CD63 d'imagerie de trafic, fusion et capture ; préparation expérimentale, ne pas assimiler tous événements de marquage à une libération quantifiée. [PMID 32282185](https://pubmed.ncbi.nlm.nih.gov/32282185/) suivi spécifique de certaines vésicules internalisées et exposition du cargo, distingue capture et libération cytosolique ; ne pas étendre à tout type de vésicule. [PMID 34846303](https://pubmed.ncbi.nlm.nih.gov/34846303/) maturation endosomale observée par dispositif expérimental, transition des marqueurs non preuve de toutes les étapes de traitement.

[PMID 27428775](https://pubmed.ncbi.nlm.nih.gov/27428775/) structure du protéasome 26S humain et assemblages distincts ; [PMID 30479383](https://pubmed.ncbi.nlm.nih.gov/30479383/) états de conformation liés à un substrat dans une préparation cryo-EM, pas vitesse universelle de dégradation cellulaire. [PMID 12381743](https://pubmed.ncbi.nlm.nih.gov/12381743/) biopsies musculaires de 11 hommes au repos, taille et nombre de granules de glycogène selon localisation ; [PMID 21486810](https://pubmed.ncbi.nlm.nih.gov/21486810/) 10 sportifs jeunes, déplétion et resynthèse selon compartiment et type de fibres ; [PMID 17272352](https://pubmed.ncbi.nlm.nih.gov/17272352/) cinq hommes, reprises après exercice à plusieurs instants : variation de nombre et taille distinctes. Ne pas généraliser à d'autres tissus, enfants ou personnes âgées et ne pas convertir volume microscopique en quantité chimique sans étalonnage.

Cytosquelette : [PMID 32579947](https://pubmed.ncbi.nlm.nih.gov/32579947/) cryotomographie en lignées HeLa et P19, organisation microtubules et autres réseaux selon cycle, courbure et structure ; [PMID 39013865](https://pubmed.ncbi.nlm.nih.gov/39013865/) microtubules de plaquettes humaines contenant parfois des filaments d'actine, repères structuraux et hypothèse de formation, ne pas faire d'une occurrence une règle universelle ; [PMID 39835692](https://pubmed.ncbi.nlm.nih.gov/39835692/) mesure in situ de réponse mécanique des réseaux, méthode expérimentale et non module élastique identique dans tous tissus. Pas de preuve candidate d'âge nouvelle ni import de paramètres. 

**État courant : 2724 C (89 initial, 198 aggregate, 2437 deferred), 224 K, 69 V candidates**, 97 registres. H1 f1–10 : 354 lignes documentaires reliées sur les tables de travail. Aucune qualification de mécanisme, de profil d'âge ni code. J0 reste ouvert.

## 63. Cytologie transversale : filaments intermédiaires, mort cellulaire, cycle et mitose (24 décembre, 06 h Paris)

[Registre C2725–C2796](P01_REGISTRE_J0_CYTOLOGIE_FILAMENTS_CYCLE_DIVISION.tsv), 72 fiches supplémentaires ; [TH08 folio 11](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0011.jpg), [folio 12](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0012.jpg). 75 lignes documentaires liées, dont les reprises filament de lamines C2553, noyau apoptotique C2514 et centriole C2581. Note 28 : le terme tonofilament est historique et décrit un faisceau, à distinguer d'un seul filament de cytokératine ; ne pas compter le faisceau et ses unités comme deux stocks. Le libellé syncollin est conservé tel que repéré, sans lui attribuer une identité biochimique ou une synonymie avec synémine sur le seul voisinage dans la nomenclature. Note 29 : l'anoïkis est décrit dans le contexte de perte d'interaction avec la matrice ; ce n'est pas une réponse automatique de toute cellule. Les dépôts extracellulaires sont des catégories à instruire séparément, sans imposer leur présence chez le sujet sain. Amyline soluble et dépôt amyloïde ne sont pas synonymes : distinguer molécules et état agrégé. 

Le cycle cellulaire n'est pas un chemin obligatoire pour toutes cellules ; une phase quiescente et un état postmitotique n'ont pas la même capacité de retour. La mitose, l'appareil de division et la cytocinèse sont distingués ; ne pas assimiler séparation du noyau à division complète. La note 30 n'inclut pas l'amitosis du fait du périmètre humain normal de la nomenclature de 2008, ne pas l'ajouter arbitrairement au profil sain. Note 31 : les anciennes descriptions chromosomales ne constituent pas une définition actuelle de chaque compartiment et les étalements sont une préparation. Les phases et formes sont des observations de l'état, pas une loi cinétique.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0225 | C2724/C2725/C2726/C2727/C2728/C2729/C2730/C2731/C2732/C2733/C2734/C2735/C2736/C2737/C2738 ; C2192/C2553 | G01 / G02 / G06 / G09 / G12 / G13 / G15 | Familles de filaments et protéines d'association, distinguer composition, assemblage, coexpression tissulaire et propriétés mécaniques. Un marqueur ne démontre ni une lignée exclusive ni un rôle. Le tonofilament au sens historique est un faisceau, pas une unité moléculaire. |
| K0226 | C2739/C2740/C2741/C2742/C2514 ; C2743 ↔ C2504/C2399/C2690/C2647 | G09 / G06 / G10 / G15 | Séparer décision de mort, morphologie, fragmentation et élimination ; distinguer détachement de matrice et déclenchement de l'anoïkis chez une cellule susceptible. Pas de probabilité de mort ni durée attribuée à chaque cellule par un seul marqueur. |
| K0227 | C2744/C2745/C2746/C2747 ; C2666/C2659 et contexte endocrine à instruire | G05 / G09 / G12 / G08 | Séparer peptide soluble sécrété, état de dépôt et mécanismes de formation. Le peptide IAPP n'est pas à lui seul un dépôt amyloïde, aucune pathologie ou agrégation obligatoire n'est instanciée dans le profil sain. |
| K0228 | C2748/C2749/C2750/C2751/C2752/C2753/C2754/C2755 ; C2415/C2416 et C2391 | G09 / G10 / G15 | Cartographie d'états : ne pas imposer un parcours ou temps constant, distinguer quiescence réversible et état postmitotique. Raccorder aux signaux, contrôle du cycle et disponibilité des ressources avec mesures indépendantes. |
| K0229 | C2756/C2757/C2758/C2581/C2760/C2763/C2764/C2765/C2766/C2768/C2769/C2770/C2771/C2772/C2773/C2774 | G09 / G14 / G15 | Structure de division transitoire ; une fibre est un ensemble, un microtubule peut ne pas atteindre le pôle. Distinguer appareil de séparation mitotique et méiotique, forces, attaches et topologie conditionnelles. |
| K0230 | C2775/C2776/C2780/C2779/C2781/C2784/C2785/C2787/C2788/C2789/C2790/C2792/C2793/C2795 | G09 / G10 / G15 | États de division, ségrégation et séparation cytoplasmique avec critères et bilans de cellules/ADN/organites distincts. Anaphase A et B distinguées, la cytocinèse peut chevaucher la télophase ; un contour morphologique ne fixe pas une transition, un nombre de copies ou une cellule fonctionnelle de plus. |

**Contrôles bibliographiques.** [PMID 1691242](https://pubmed.ncbi.nlm.nih.gov/1691242/) immunogold dans biopsies de peau humaine normale, distribution de vimentine selon fibroblastes, cellules dendritiques et mélanocytes, non mesure de contrainte. [PMID 3669613](https://pubmed.ncbi.nlm.nih.gov/3669613/) coexpression de familles de filaments dans tissus de fœtus humains de 12–14 semaines et tissus adultes, ne pas attribuer une lignée sur un seul marqueur ni extrapoler à tous âges. [PMID 9096782](https://pubmed.ncbi.nlm.nih.gov/9096782/) cartographie d'expression dans parois artérielles adultes, différences entre couches et types artériels ; [PMID 11270122](https://pubmed.ncbi.nlm.nih.gov/11270122/) variation de distribution des protéines lors de lactation humaine par immunologie, distinguer état maternel et âge chronologique. [PMID 2198025](https://pubmed.ncbi.nlm.nih.gov/2198025/) muscle utérin humain enceinte/non enceinte et culture, différences entre culture et tissu fraîchement isolé. 

Mort cellulaire : [PMID 8106557](https://pubmed.ncbi.nlm.nih.gov/8106557/) perte d'adhérence dans des modèles cellulaires et dépendance au contexte de sensibilité, ne pas transformer le détachement en probabilité universelle de mort. [PMID 12094860](https://pubmed.ncbi.nlm.nih.gov/12094860/) marquage de caspase-3 activée avant évacuation de cellules d'épithélium intestinal humain normal, distinct de la morphologie tardive. [PMID 10503269](https://pubmed.ncbi.nlm.nih.gov/10503269/) 140 biopsies de 51 personnes 19–74 ans obtenues lors de coloscopies, observations ultrastructurales du devenir de cellules épithéliales, pas norme de vitesse ni cohorte de 140 personnes saines. [PMID 12701681](https://pubmed.ncbi.nlm.nih.gov/12701681/) immunolocalisation d'amyline dans îlots adultes humains normaux, non flux ou dépôt démontré ; [PMID 2055340](https://pubmed.ncbi.nlm.nih.gov/2055340/) mesures plasmatiques basales et stimulées avec groupes de référence et diabétiques séparés, non mesure de dépôt. 

Cycle et division : [PMID 24075009](https://pubmed.ncbi.nlm.nih.gov/24075009/) capteur d'activité CDK2 et suivi en culture : plusieurs trajectoires après mitose, ne pas traduire une activité de capteur en règle universelle de G0. [PMID 1532660](https://pubmed.ncbi.nlm.nih.gov/1532660/) associations et activité de kinases au cours de phases dans systèmes de cellules humaines, distinctes d'une mesure tissulaire in vivo. [PMID 35894209](https://pubmed.ncbi.nlm.nih.gov/35894209/) tomographie des fuseaux métaphasiques de HeLa, environ la moitié des microtubules kinétochoriens atteignent le pôle dans ces reconstructions ; [PMID 35876665](https://pubmed.ncbi.nlm.nih.gov/35876665/) publication parallèle réutilisant ces données avec imagerie et modélisation, ne pas compter comme réplication indépendante de la géométrie. [PMID 26258631](https://pubmed.ncbi.nlm.nih.gov/26258631/) imagerie du remodelage de kinétochores en cellules humaines cultivées, critères d'attache et compaction distincts. [PMID 38744280](https://pubmed.ncbi.nlm.nih.gov/38744280/) étude comparative homme/souris/poulet, organisation centromère/kinétochore et cohésine, non extrapolation de paramètres entre espèces. [PMID 17560789](https://pubmed.ncbi.nlm.nih.gov/17560789/) observation temporelle de fuseau de HeLa et faisceaux interprétés comme anneau de contraction, ne pas convertir ces formes en mesure de force ou de séparation effective. Aucun paramètre importé, aucune nouvelle preuve V d'âge.

**État courant : 2796 C (89 initial, 198 aggregate, 2509 deferred), 230 K, 69 V candidates**, 98 registres. H1 f1–12 : 429 lignes documentaires reliées sur les tables de travail. Aucune lignée, phase, cause de mort, fonction ou âge qualifié. J0 reste ouvert.

## 64. Cytologie transversale : chromosomes, ploïdie et méiose (24 décembre, 06 h 30 Paris)

[Registre C2797–C2877](P01_REGISTRE_J0_CYTOLOGIE_CHROMOSOMES_MEIOSE.tsv), 81 fiches supplémentaires ; [TH08 folio 13](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0013.jpg), [folio 14](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0014.jpg). 88 lignes nouvellement liées. Les quatre renvois explicites au chromatosome, au nucléosome, à la fibre chromatinienne et à la NOR réemploient C2559/C2560/C2557/C2575. La chromatine sexuelle et le microtubule kinétochorien réemploient C2568/C2769 avec contexte différent. Les deux formulations hétérosome et chromosome sexuel ont un même repère descriptif, synonymie à revoir. Les termes historiques X « féminin » et Y « masculin » décrivent le classement chromosomique, ne déterminent pas seuls le phénotype ni l'expression. La définition d'un gène n'est ni une mesure d'expression ni une règle de transition à T+1 ; l'objectif scientifique reste de relier ensuite les mécanismes établis. La sphérule centromérique .00031 présente un équivalent anglais discordant ; ne pas assimiler sans preuve ce terme au nodule de recombinaison méiotique. Le chromosome télocentrique est une classe de morphologie, pas une instance à inclure dans le caryotype humain de référence. Les bandes cytogénétiques dépendent de la méthode. Ploïdie et nombre de copies, quantité d'ADN avant/après S, nombre de noyaux par cellule, et nombre de cellules ne sont pas interchangeables. Plusieurs états sont possibles dans un tissu sain.

Pour la méiose, le classement historique des divisions et les termes pré-/postréduction ne justifient pas de voies alternatives humaines non documentées. Le complexe synaptonémal est transitoire, le nodule de recombinaison est un repère distinct de l'échange établi par observation génomique ; la synapsis méiotique n'est pas une synapse nerveuse. L'intercinèse ne signifie pas une nouvelle synthèse d'ADN de type S. Les contextes ovocyte/spermatocyte et leurs arrêts sont à distinguer, sans mécanisme obligatoire de sortie identique ni pathologie implémentée.

| Liaison | Participants / interface | Groupes | Décision proposée et limites |
|---|---|---|---|
| K0231 | C2795/C2797/C2798/C2799/C2800/C2568 ; C2816/C2554/C2555/C2556/C2560/C2559 | G09 / G14 / G15 | Séparer constitution chromosomique, gène annoté, isoformes, état épigénétique et expression tissulaire. Une séquence ou un chromosome sexuel seul ne suffit pas à déduire le phénotype ni l'activité temporelle. |
| K0232 | C2801/C2802/C2807/C2804/C2821/C2823/C2575/C2827/C2828/C2769 | G09 / G15 | Architecture du chromosome, attache du fuseau, chromatide, locus et état. Les bandes cytogénétiques et la constriction ne sont pas la séquence ni une loi d'activation. Ne pas imposer un nombre de télomères, une longueur ou une géométrie constante à chaque état. |
| K0233 | C2829/C2830/C2831/C2832/C2833/C2834/C2835 ↔ C2404/C2405/C2406/C2752/C2795/C2827 ; C0143 contexte hépatique | G05 / G09 / G10 / G14 / G15 | Distinguer jeux chromosomiques par noyau, nombre de noyaux par cellule, contenu ADN et état de réplication, identité de cellule et renouvellement. Polyploïdisation physiologique possible selon tissu/âge, pas état pathologique par définition. Ne pas assimiler la mesure d'une quantité d'ADN à une transition cellulaire démontrée. |
| K0234 | C2836/C2837/C2838/C2839 ; C2842/C2843/C2844/C2847/C2848/C2849/C2850/C2851/C2852/C2853/C2857/C2858/C2859/C2860/C2861/C2862/C2863/C2864 | G14 / G15 / G09 | Cartographie de prophase méiotique, séparer appariement, marqueur de recombinaison et échange réalisé. Les bivalents/tétrades agrègent des chromosomes/chromatides, sans stock supplémentaire. Distinguer ovogenèse fœtale, maturation ultérieure et spermatogenèse, sans taux global ou intervention. |
| K0235 | C2843/C2865/C2866/C2867/C2868/C2869/C2870/C2871/C2872/C2873/C2874/C2875/C2876/C2877 ↔ C2765/C2833/C2827 | G14 / G15 / G09 | Deux divisions distinctes, ségrégation des homologues puis sœurs, pas nouvelle réplication S imposée pendant l'intercinèse. Distinguer les arrêts physiologiques, les catégories de sortie, la ploïdie, quantité d'ADN et séparation des cellules ; ne pas prescrire une paire ou un nombre identique de gamètes fonctionnels. |

**Contrôles bibliographiques.** [PMID 35357919](https://pubmed.ncbi.nlm.nih.gov/35357919/) T2T-CHM13 : assemblage de référence complété des chromosomes hors Y, régions répétées centromériques et bras acrocentriques. [PMID 37612512](https://pubmed.ncbi.nlm.nih.gov/37612512/) référence T2T-Y issue de HG002, distincte de la personne/lignée de la référence CHM13 ; ne pas présenter combinaison des références comme génome d'un individu. [PMID 37612510](https://pubmed.ncbi.nlm.nih.gov/37612510/) comparaison de 43 assemblages Y, variations structurales, pas une séquence humaine universelle. [PMID 35357911](https://pubmed.ncbi.nlm.nih.gov/35357911/) cartographie centromérique et épigénétique, variations et comparaisons entre individus ; [PMID 35357915](https://pubmed.ncbi.nlm.nih.gov/35357915/) annotation d'accessibilité, méthylation et marques, même programme de référence et six individus pour certaines comparaisons, non validation indépendante de transitions. [PMID 29022598](https://pubmed.ncbi.nlm.nih.gov/29022598/) plus de 5 500 transcriptomes de 449 individus sur 29 tissus et 940 cellules analysées, échappement à l'inactivation du X variable selon gène, individu et tissu ; ce ne sont pas des transitions d'une cellule suivie dans le temps. Aucun import de séquences, données ni paramètres.

Ploïdie et renouvellement : voir V0070 ci-dessous. [PMID 8148960](https://pubmed.ncbi.nlm.nih.gov/8148960/) parenchyme hépatique normal de 155 individus, de 1 jour à 92 ans, cytophotométrie ADN ; distingue classes mono-/binucléées et contenu, non observation de chaque division. [PMID 35649419](https://pubmed.ncbi.nlm.nih.gov/35649419/) datation rétrospective radiocarbone du foie adulte et modèles de renouvellement distincts des comptes morphologiques. Ne pas attribuer une fréquence de division à toute cellule polyploïde ou diploïde. [PMID 2846856](https://pubmed.ncbi.nlm.nih.gov/2846856/) cytométrie de masse ADN et microscopie binucléation, résultats du sous-groupe de cinq foies normaux isolés des groupes pathologiques ; méthodes et définitions explicites à comparer.

Méiose : [PMID 11992253](https://pubmed.ncbi.nlm.nih.gov/11992253/) marqueurs MLH1 d'ovocytes fœtaux en pachytène, hétérogénéité cellulaire des foyers ; [PMID 15235794](https://pubmed.ncbi.nlm.nih.gov/15235794/) marques de réparation, complexe synaptonémal et organisation de télomères, différences observées entre lignées humaines, ne pas déduire la durée de toute la méiose ou le nombre final de gamètes. [PMID 33306948](https://pubmed.ncbi.nlm.nih.gov/33306948/) plus de 7 000 ovocytes issus de 160 prélèvements, variation des marqueurs de recombinaison, pas 7 000 donneuses ni suivi jusqu'au gamète. [PMID 15578224](https://pubmed.ncbi.nlm.nih.gov/15578224/) foyers MLH1 dans spermatocytes de 11 donneurs, variations individuelles ; [PMID 15467369](https://pubmed.ncbi.nlm.nih.gov/15467369/) plus de 2 000 spermatocytes de 25 personnes, répartition des marqueurs, pas mesure de toutes les étapes. [PMID 22049685](https://pubmed.ncbi.nlm.nih.gov/22049685/) dix hommes fertiles, pas de corrélation d'âge statistiquement détectée dans ce groupe, non preuve d'absence universelle d'effet. [PMID 20634189](https://pubmed.ncbi.nlm.nih.gov/20634189/) marquages de cohésines en ovocytes à différents stades, expressions et cohortes variables ; [PMID 22823533](https://pubmed.ncbi.nlm.nih.gov/22823533/) œufs maturés in vitro issus de tissus chirurgicaux de sujets de 16,4–49,7 ans, observables de cohésion, pas modèle de fertilité d'une personne. [PMID 26045437](https://pubmed.ncbi.nlm.nih.gov/26045437/) suivi de plus de 100 ovocytes humains vivants en culture, fuseau formé sans le centrosome classique ; ne pas transposer les assemblages mitotiques somatiques ni la durée dans ce protocole à toutes méioses. Toutes ces références éclairent les mécanismes et limites sans définir une trajectoire clinique.

| Preuve candidate | Groupes | Liaisons |
|---|---|---|
| [V0070 – ploïdie et renouvellement hépatocytaire selon âge](P01_V0070_PLOIDIE_RENOUVELLEMENT_HEPATOCYTES.md) | G05/G09 | K0233/K0228 |

**État courant : 2877 C (89 initial, 198 aggregate, 2590 deferred), 235 K, 70 V candidates**, 99 registres. Les 7 tables TH08 H1.00 (f1–14, 517 lignes documentaires consolidées) ont désormais un rattachement C pour chaque ligne, y compris les catégories, renvois et occurrences contextuelles ; 501 codes distincts au relevé initial, ne pas compter 517 structures. Rattachement de référence n'est pas une qualification du grain, de la fonction ou du cycle de vie. Les mécanismes moléculaires, la totalité des reconstructions d'âge et les autres chapitres restent ouverts ; aucun code. J0 reste ouvert.

## 65. Histologie générale : catégories tissulaires, polarité et renouvellement

Relecture des [folios 15](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0015.jpg) et [16](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0016.jpg) de TH08, [relevé](P01_AUDIT_TH08_H200_FOLIOS015_016.tsv), [registre](P01_REGISTRE_J0_HISTOLOGIE_GENERALE_ETATS.tsv). Les 63 ancrages existants sont conservés. Neuf catégories ajoutées, la rubrique des précurseurs réutilise C2415/C2416 sans assimiler toutes les lignées aux cellules souches. Le renvoi endothélial H2.00.01.0.00003 f15/f16 conserve C1068 ; note 34 décrit un regroupement morphologique, non une identité embryologique. La note 32 porte sur un titre, pas une nouvelle structure. Les huit transformations nommées sont des catégories à instruire, jamais des états de départ sains prédéfinis.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0236 | C2878/C1059/C1060 ↔ C1061/C1062/C1063/C1064/C1065; C1074/C1075 | G09 / G05 / G03 | Décomposer cellules, parenchyme fonctionnel, soutien et frontières sans stock redondant. Les définitions et couches varient avec territoire et méthode ; mesurer composition, surfaces et passage séparément, ne pas imposer une couche fibroréticulaire dans chaque membrane. |
| K0237 | C1066/C1076–C1084 ↔ C2483/C2488/C2460/C2473/C1061; C1085/C1088/C1093–C1099 | G02 / G03 / G05 / G09 | Cartographier orientation, contacts, volume luminal et espace basolatéral ; mesurer transport orienté, sécrétion et surface disponible plutôt que faire de la polarité un débit. Distinguer face basale et lame extracellulaire; microvillosités, stéréocils et cils ne partagent pas nécessairement la même fonction. |
| K0238 | C2879–C2886 ↔ C2415/C2416/C1070/C0132/C2044/C2748/C2752/C2739 | G05 / G09 / G15 | Bilan de populations, taille, différenciation, mort/extrusion, matrice et renouvellement. Maintien de l'architecture possible malgré variation du nombre de cellules en cycle. Distinguer effets du développement, âge normal et formes pathologiques ; aucune transition ou vitesse définie par le seul terme. |

**Preuve candidate** : [V0071 — renouvellement épithélial et âge](P01_V0071_RENOUVELLEMENT_EPITHELIAL_AGE.md) G05/G09, K0238. Les indices de marquage sur coupes et la morphologie ne constituent pas une mesure directe du temps de vie, du flux d'absorption, ni un suivi d'une cellule. Des références sur la polarité et le transport en cultures humaines complètent K0237 sans qualification in vivo : [PMID 35547177](https://pubmed.ncbi.nlm.nih.gov/35547177/), [35513245](https://pubmed.ncbi.nlm.nih.gov/35513245/). Voir dossier §65.

**État courant : 2886 C (89 initial, 198 aggregate, 2599 deferred), 238 K, 71 V candidates**, 100 registres. Les 73 lignes du relevé f15–16 sont reliées (rubriques comprises) ; TH08 total 2406/4195, pas 2406 fonctions. Aucun profil ni mécanisme qualifié ; aucun code. J0 reste ouvert.

## 66. Microstructure musculaire : protéines, sarcomère et réticulum

Relecture des [folios 29](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0029.jpg) et [30](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0030.jpg) : [relevé](P01_AUDIT_TH08_H200_FOLIOS029_030.tsv), [registre](P01_REGISTRE_J0_MICROSTRUCTURE_MUSCULAIRE_DETAILLEE.tsv). 38 ancrages fins ajoutés aux 61 lignes auparavant liées par contexte. Le renvoi imprimé au filament mince diffère sur les deux folios : la ligne composite est scindée, d'où **62 lignes documentaires** toutes liées, sans créer une nouvelle structure pour ce renvoi. C0553 garde son rapprochement C2719 par contexte, jamais C2592. La caveola f29 reste associée à C0560 (contexte C2679) et jamais à l'endosome C2682. La référence identique du filament épais H2.00.05.1.00005 f29/30 reste une ligne consolidée. La note 53 est historique : distinguer types et isoformes selon espèce, méthode et période ; aucune assimilation automatique 2b/2x chez l'humain. Catégories striées et lisses restent différentes.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0239 | C2887–C2903/C0551/C0552/C0553 ↔ C2719/C2723/C2728/C0550 | G01 / G02 / G06 | Distinguer stocks moléculaires, isoformes, assemblages, site et états de liaison ; mesurer séparément l'activation par calcium et la mécanique (force, longueur, vitesse). Les protéines nommées ne sont pas un taux de contraction. Ne pas imposer la troponine comme règle du lisse. |
| K0240 | C2904–C2909/C0554/C0545/C0566 ↔ C2921/C0550/C0542 | G01 / G02 / G06 | Ancrage membranaire et transmission mécanique à distinguer du filament et de l'insertion terminale. Composition des complexes, géométrie, force transmise et déformation sont des observables distinctes. |
| K0241 | C2910/C2911/C2912/C2913/C2914–C2921 ↔ C0550/C0552/C0553 ; C0564/C0565/C0012 | G01 / G02 / G05 / G06 | Décrire répétitions, bandes, lignes et connexions par type musculaire, posture et activation. Les limites partagées ne constituent pas des stocks supplémentaires. Distinguer longueur de sarcomère, de fibre et de muscle, types histochimiques et isoformes mesurées. |
| K0242 | C2922/C2923/C2924/C0568/C0567/C0569 ↔ C0545/C0550 ; C0579/C0581/C0583 | G01 / G02 / G06 | Compartiments réticulaires et tubules de membrane distincts ; couplage excitation-contraction à vérifier par territoire, signal, calcium, force et temps. Ne pas transposer une triade striée non cardiaque à une dyade cardiaque ni à une cellule lisse. |

**Preuve candidate** : [V0072 — sarcomère et mécanique selon âge](P01_V0072_SARCOMERE_CONTRACTILITE_AGE.md) G06, K0239/K0241. Mesures de longueur au repos dans plusieurs postures distinctes de force en fibre perméabilisée, sensibilité calcique et couple articulaire. La validation de la transmission via costamères et des couplages temporels reste ouverte. Dossier §66.

**État courant : 2924 C (89 initial, 198 aggregate, 2637 deferred), 242 K, 72 V candidates**, 101 registres. TH08 2407/4196 lignes liées, dénominateur corrigé d'une ligne documentaire distincte ; pas une structure de plus pour le renvoi. Aucune fonction ni âge qualifiés, aucun code. J0 reste ouvert.

## 67. Revêtements, sécrétions et tissus de soutien

Relecture [f17](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0017.jpg), [f18](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0018.jpg), [f19](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0019.jpg), [f20](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0020.jpg). [Relevé f17–18](P01_AUDIT_TH08_H200_FOLIOS017_018.tsv) : 85 lignes déjà liées, deux enrichies par les références cytologiques/régionales sans nouveau C. Note 35 distingue des usages locaux de l'acinus et de l'alvéole ; ne pas imposer une synonymie. F19 : les deux entrées myoépithéliales gardent leurs références distinctes et un repère générique C1195, et le rapprochement de contraste C0712 ne vaut pas identité avec le follicule endocrine C1218. [Relevé f19–20](P01_AUDIT_TH08_H200_FOLIOS019_020.tsv) et [registre](P01_REGISTRE_J0_TISSUS_CONJONCTIFS_MATRICE.tsv) : 48 lignes supplémentaires reliées, 46 fiches ajoutées, réemploi de C0764 et C0703. C1000 était déjà reliée ; C0847 reste une occurrence médullaire de fibre réticulaire. Note 36 : classe transversale de soutien, pas propriété mécanique commune ; note 37 : diversité des familles de collagènes, sans assimilation au type I.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0243 | C1103–C1142/C1074/C1061/C1080/C1082 ↔ C1138/C2121/C2721/C2046 ; C2483/C2488 | G01 / G02 / G03 / G05 / G08 / G09 / G13 / G14 | Architecture de revêtement, orientation et aire d'interface distinctes de transport, renouvèlement, fonction sensorielle ou reproduction. Endothélium, mésothélium, urothélium et épithéliums stratifiés n'ont pas une loi commune de perméabilité. Les régions et catégories ne s'additionnent pas. |
| K0244 | C1143–C1155/C1156–C1180 ↔ C1191–C1219/C1061/C2657/C2660/C2666 ; C1184/C1059 | G02 / G05 / G08 / G09 / G12 / G14 | Distinguer source, destination, transport, modes de libération, architecture terminale et voies de sortie. Sécrétion endocrine, exocrine et signal intracrine ne sont pas des stocks interchangeables ; une morphologie acinaire ne fixe pas le débit, un conduit n'est pas forcément passif, et une glande amphicrine n'impose pas la double sécrétion de toutes ses cellules. |
| K0245 | C2925–C2939/C0703/C0764 ↔ C2940/C2945/C2946/C2415/C2416 ; C2739/C2748 | G05 / G06 / G07 / G08 / G09 / G10 / G11 / G13 | Bilan des populations, de leurs états et de la matrice produite ou remodelée. Fibroblaste, fibrocyte, myofibroblaste et cellule lisse ne se déduisent pas de leur forme seule. Rapporter localisation, identité et état séparément pour macrophages, mastocytes et cellules pigmentaires. |
| K0246 | C2940–C2946 ↔ C1184/C1061/C2399 ; C2947–C2953/C0847 | G03 / G06 / G08 / G09 / G10 | Séparer eau, espèces dissoutes et matériau matriciel, composition moléculaire, charge, fibrilles, fibres et faisceaux. L'hydratation et le transport ne se déduisent pas du seul inventaire de molécules ; éviter le double comptage du collagène et de ses assemblages. |
| K0247 | C1000/C2954–C2960 ↔ C2949/C2950/C2961–C2970 ; C2927/C2936/C0208/C0209 | G01 / G02 / G06 / G08 / G09 | Organisation élastique et collagénique, distribution des orientations et propriétés mécaniques mesurées à différentes échelles. Distinguer déformation, raideur, relaxation et composition ; le niveau de fibre ou faisceau ne fixe pas la compliance du tissu ni celle d'un organe. Examiner les variations saines d'âge sans mélanger exposition et âge. |

**Preuve candidate** : [V0073 — matrice dermique, fibroblastes et âge](P01_V0073_MATRICE_DERMIQUE_FIBROBLASTES_AGE.md) G06/G09, K0245/K0247. Distinguer peau protégée du soleil et exposée ; une mesure de rigidité de faisceau ne prouve pas une rigidité de peau entière. Dossier §67. Aucun modèle, tissu ou âge qualifié.

**État courant : 2970 C (89 initial, 198 aggregate, 2683 deferred), 247 K, 73 V candidates**, 102 registres. Les 76 lignes du relevé f19–20 ont un C, TH08 2455/4196. Aucun code. J0 reste ouvert.

## 68. Tissus de soutien, adipeux, cartilage et composantes hématologiques

Relecture des folios TH08 [21](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0021.jpg), [22](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0022.jpg), [23](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0023.jpg), [24](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0024.jpg), [25](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0025.jpg), [26](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0026.jpg), [27](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0027.jpg), [28](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0028.jpg). [Registre](P01_REGISTRE_J0_TISSUS_ADIPEUX_ET_HEMATOLOGIE_DETAIL.tsv) : 18 fiches et 8 reprises contextuelles. Les quatre tables [21–22](P01_AUDIT_TH08_H200_FOLIOS021_022.tsv), [23–24](P01_AUDIT_TH08_H200_FOLIOS023_024.tsv), [25–26](P01_AUDIT_TH08_H200_FOLIOS025_026.tsv), [27–28](P01_AUDIT_TH08_H200_FOLIOS027_028.tsv) totalisent 275 lignes liées après comblement de 26 lacunes. La référence imprimée f21 H2.00.03.3.03006 est conservée à côté de H2.00.03.0.03006 f20/f27 : C2952 et contexte C0847 sans second stock. Notes 38–42 : préciser contexte embryonnaire, chondroïde historique, cellules de bordure et endoste, pas d'identité systématique avec les couches ou voies de l'adulte. Note 43 : distinction des colonies en culture et unités hématopoïétiques in vivo ; ne pas déduire une lignée d'un protocole seul. Notes 44–47 : phénotypes historiques et catégories morphologiques, non potentiel individuel, pas d'échange des structures musculaires de populations différentes.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0248 | C2971/C2972 ↔ C2929/C2952/C0847/C0812/C2940/C2941 | G08 / G09 / G10 / G15 | Distinguer soutien gélatineux, réseau réticulaire, cellules, matière et fluide. Contexte embryonnaire ou médullaire et type de fibre ne fixent pas un coefficient d'échange ou une durée de développement. |
| K0249 | C2973–C2977/C2930/C0155 ↔ C2704/C2705/C2600 ; C2223/C2342/C2087 | G05 / G07 / G09 / G11 | Stocks lipidiques régionaux, composition cellulaire, transport de substrats, activité mitochondriale et chaleur distincts. Ne pas traiter la morphologie uniloculaire ou multiloculaire comme mesure de thermogenèse, ni la captation du glucose comme puissance thermique. Comparer les conditions et âges séparément. |
| K0250 | C0979–C0999/C2978–C2980 ↔ C0898/C0900/C0902/C0905/C0908/C0405 | G06 / G11 / G15 | Cartilage, périchondre, matière minérale et tissu osseux distincts ; formation, résorption et état structural à vérifier par territoire et âge. La catégorie chondroïde historique ne doit pas introduire une transition de développement par analogie. Respecter les zones et processus conditionnels. |
| K0251 | C0055/C0765/C0766/C0186/C2981–C2986 ↔ C0054/C0056/C0201 | G01 / G09 / G10 | Séparer nombre de globules, volume cellulaire, concentration, contenu en hémoglobine, dispersion, état de membrane et agrégation. Le MCV et le RDW ne fournissent ni la distribution individuelle intégrale ni le taux de production. Aucun état morphologique pathologique injecté par défaut au sain. |
| K0252 | C2987/C2988/C0797–C0815/C0182/C0183/C0844/C0672 ↔ C0055/C0057/C0058/C2568 | G01 / G08 / G09 / G10 / G15 | Distinguer précurseurs embryonnaires, sites de production postnataux, microenvironnement, états de différenciation, sortie et renouvellement. Une colonie observée en culture ne mesure ni nombre exact de souches in vivo ni potentiel de chaque cellule ; pas d'âge de bascule imposé par nomenclature. |

**Preuves candidates** : [V0074 — tissu adipeux et activité selon âge](P01_V0074_TISSU_ADIPEUX_BRUN_AGE.md) G05/G07 K0249 ; [V0075 — indices érythrocytaires et âge](P01_V0075_INDICES_ERYTHROCYTAIRES_AGE.md) G01/G10 K0251. Les comparaisons portent sur des mesures, non sur une pathologie ou une trajectoire d'organisme qualifiée. Dossier §68.

**État courant : 2988 C (89 initial, 198 aggregate, 2701 deferred), 252 K, 75 V candidates**, 103 registres. TH08 2481/4196 lignes liées, quatre tables f21–28 complétées en références. Aucun âge ni mécanisme qualifié, aucun code. J0 reste ouvert.

## 69. Microstructure neuronale : compartiments, prolongements et formes

Relecture TH08 [folio 31](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0031.jpg), [folio 32](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0032.jpg). [Registre](P01_REGISTRE_J0_MICROSTRUCTURE_NEURONALE.tsv) : 44 nouvelles fiches, 46 lignes reliées (une double référence axolemmale et un réemploi du neurofilament). [Relevé f31–32](P01_AUDIT_TH08_H200_FOLIOS031_032.tsv) : 79/79 lignes avec C. Les 33 références musculaires préexistantes ont été relues ; H2.00.05.2.02015–18 au f31 ne sont pas les mêmes contextes que f85–86, conserver la table compagnon H309. La note 54 désigne la membrane du neurone, pas l'enveloppe gliale. Notes 55–56 : ne pas confondre toute fibre nerveuse et axone. Deux références axolemmales f32, H2.00.06.1.00003 et H2.00.06.0.00004, pointent vers C2992 sans dédoubler la frontière. Le renvoi H1.00.01.3.01032 f32 porte un libellé de neurofilament : proposition C2736 par libellé, code cytologique effectivement H1.00.01.3.02031 f11 ; le code .01032 f7 désigne C2611, distinct. Aucune correction silencieuse.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0253 | C2989/C2990/C2991/C2992/C2993 ↔ C2399/C2392/C1072 | G12 / G13 | Séparer territoire neuronal, compartiment intracellulaire et membrane ; conserver parenté structurale sans ajouter de stock ; mesurer potentiel, surface et capacité membranaire indépendamment. |
| K0254 | C2995/C3007/C3009/C3010 ↔ C2993/C2992 | G12 / G13 | Distinguer seuil d'initiation, temps de propagation et réponse somatique ; une densité microscopique ne fixe pas de conductance. Vérifier selon type cellulaire et conditions. |
| K0255 | C2999/C3000–C3006/C3011–C3017 ↔ C0537/C1589/C1590/C1609 | G12 / G13 / G06 | Distinguer localisation, direction relative, branches, terminaisons et cibles. Ne pas déduire une transmission d'une proximité ni une vitesse commune ; le cas neurohémal n'est pas assimilé à une synapse motrice. |
| K0256 | C3018–C3032/C2994 ↔ C2993/C2996/C2997/C2736/C2615/C2621 | G12 / G13 | Séparer arborisation, densité et forme d'épines, transport intracellulaire et réponses électriques. Mesurer par couche, région et âge ; ne pas convertir une densité d'épines en nombre de synapses fonctionnelles ni un profil morphologique en trajectoire. |

**Preuve candidate** : [V0076 — neurones corticaux et âge](P01_V0076_NEURONES_CORTICAUX_AGE.md) G12/G13, K0253/K0254/K0256. L'électrophysiologie sur prélèvements chirurgicaux ne constitue pas un étalon de sujet sain. Dossier §69.

**État courant : 3032 C (89 initial, 198 aggregate, 2745 deferred), 256 K, 76 V candidates**, 104 registres. TH08 2527/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code, aucun mécanisme ou âge qualifié. J0 reste ouvert.

## 70. Classes neuronales, terminaisons et contacts synaptiques

Relecture des folios TH08 [33](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0033.jpg) et [34](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0034.jpg). [Registre](P01_REGISTRE_J0_TERMINAISONS_SYNAPSES.tsv) : 62 nouvelles fiches. [Relevé f33–34](P01_AUDIT_TH08_H200_FOLIOS033_034.tsv) : 63/63 lignes documentaires liées, dont 62 nouvelles (quatre lignes à deux contextes f33/f34, trois réemplois C1591/C3016/C3017 parmi les nouvelles lignes, un double code du ruban C3069). La vésicule C1585 était déjà liée. 
- Les notes 57–58 distinguent neurone unipolaire et pseudounipolaire, direction de transmission et dénomination morphologique des prolongements. Les rôles afférent/efférent ne sont pas des formes exclusives.
- H2.00.06.1.01001–04 porte deux séries de libellés, terminaison f33 (C3051–C3054) et catégorie de synapse f34 (C3091–C3094). Les deux contextes restent traçables sans fusion des entités. Les codes .01005–08 f33 et .2.00001–08 f33–34 seront confrontés au f35 séparément.
- H2.00.06.1.00028 f33 : bouton C3016, le code au f32 désigne le calice C3017. Le calice terminal f33 .01005 est rapproché contextuellement de C3017, non identité imposée. H2.00.01.1.02024 f33 est le renvoi électrique imprimé : C3059 et C2500, code H1.00.01.1.02024 de la cytologie. H2.00.06.2.00011/.00026 f34 : même libellé de ruban C3069. Les notes 59–62 décrivent organisation, catégorie de médiateurs et morphologie, sans fournir leurs paramètres.
- Correction de transcription au f34 : le synaptosome est imprimé H2.00.06.1.00033 (table et note 63), pas .2.00033. Conserver C3090 comme préparation expérimentale distincte de C3022 (branche dendritique tertiaire f32, même code imprimé). Les 4196 lignes restent inchangées ; les chaînes de codes distinctes passent de 4025 à 4024 après vérification des 60 tables. Les mentions « Type 1 » pour symétrique et « Type 2 » pour asymétrique sont conservées telles qu'imprimées, sans les réconcilier automatiquement avec d'autres classifications.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0257 | C3035–C3048 ↔ C2990/C2993/C2999/C3007/C3018 | G12 / G13 / G06 | Les classes morphologiques et rôles de circuit se croisent ; une même cellule ne doit pas être dupliquée par ses étiquettes. Vérifier origine/cible, ordre de propagation et réponse de l'effecteur. |
| K0258 | C3051/C3056/C3057/C3016/C3017 ↔ C2212/C0537/C1589/C1609 | G12 / G13 / G06 | Distinguer stimulus, transduction, propagation, cible et action. Une terminaison ou une dilatation visible ne suffit pas à prouver un transfert. |
| K0259 | C3058/C3059/C3060 ↔ C2500/C3061/C3062/C3075/C3077 | G12 / G13 | Distinguer courant au contact communicant, exocytose chimique, quantité de médiateur dans la fente, fixation et réponse. Comparer mesure de délai, amplitude, échec et récupération, sans imposer un gain unique ni double stock de vésicules. |
| K0260 | C3069/C3082/C3083/C3084 ↔ C3070/C3062/C3078 | G12 / G13 | Relier structure des rubans à mesure de libération et réponse de la cible dans un territoire identifié ; distinguer dénombrement morphologique et flux, pas de loi universelle de synapse à ruban. |
| K0261 | C3091/C3092/C3093/C3094/C3085–C3089 ↔ C3025/C3090 | G12 / G13 | Cartographier participants et direction de chaque contact ; séparer forme, type de médiateur, densité par volume et réponse électrique. Les synaptosomes sont une préparation, non des unités in vivo supplémentaires. |

**Preuve candidate** : [V0077 — densité et transmission synaptiques selon l'âge](P01_V0077_SYNAPSES_DENSITE_ET_TRANSMISSION_AGE.md), G12/G13 K0259–K0261. Distinguer densités de profils post mortem, données de prélèvement chirurgical, marqueurs fœtaux et mesures de réponse. Dossier §70.

**État courant : 3094 C (89 initial, 198 aggregate, 2807 deferred), 261 K, 77 V candidates**, 105 registres. TH08 2589/4196 lignes reliées ; TA2 3198/7113 inchangé. Aucun mécanisme, âge ou code qualifié. J0 reste ouvert.

## 71. Interfaces synaptiques, glies et microstructure des gaines nerveuses

Relecture officielle TH08 [35](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0035.jpg), [36](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0036.jpg), [37](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0037.jpg). [Registre](P01_REGISTRE_J0_GLIE_MYELINE_CONTACTS.tsv) : 76 nouvelles fiches, quatre réemplois dont deux liens déjà présents ; [table f35–37](P01_AUDIT_TH08_H200_FOLIOS035_037.tsv) : 80/80 lignes reliées (78 nouvelles). 
- Collisions de f35 : H2.00.06.1.01005–08 y désignent trois types de contacts et la classe excitatrice (C3095–C3098) ; f33 ces codes désignent terminaison en calice, dilatation préterminale, récepteur, effecteur. H2.00.06.2.00001–08 f35 désignent glie, catégories et composants gliaux C3107–C3114, pas les catégories synaptiques f33–34. Conserver les contextes et les références imprimées.
- Note 64 : position par rapport au parenchyme glandulaire plutôt que suffixe renvoyant à la membrane cellulaire. C1609 réemployé pour le contact neurohémal ; C0537 conservé pour la jonction motrice, C1586/C1587 pour les cellules épendymaire et tanycyte. Les astrocytes régionaux, les filaments gliaux et les limites tissulaires ne sont pas la même entité. La limite gliale n'est notamment pas la barrière endothéliale.
- Note 65 : conserver le terme de Schwann et son alias historique ; les répétitions de H2.00.06.2.01018 (oligodendrocyte) et .02003 (Schwann) au f36 restent une fiche par type, non une nouvelle cellule dans la sous-section de la gaine. Notes 66–70 : distinguer prolongements interdigités, fente et matériel nodaux, séparation des lamelles, poches paranodales et géométrie de l'axone. 
- Les 11 tables H2.00 f15–37 comptent maintenant 793/793 lignes documentaires avec C. Cela clôt le raccord documentaire de ces tables, pas la qualification des correspondances, des mécanismes physiologiques ni de tous les âges.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0262 | C3095–C3101/C3102/C3103/C3106/C0537/C1609 ↔ C3058/C3060/C3091 | G01 / G05 / G06 / G08 / G12 / G13 | Distinguer topologie, effet excitateur/inhibiteur et direction relative ; mesurer signal et réponse de la cible neurogliale, musculaire, glandulaire, vasculaire ou neurohémale séparément. |
| K0263 | C3107/C3111/C3116–C3128/C1586/C1587 ↔ C0477/C1601/C2735 | G08 / G09 / G12 / G13 | Distinguer cellules gliales, limites superficielle, vasculaire et ventriculaire, mouvement ciliaire et flux à travers barrières. Vérifier séparément interface, transport, quantité et échange. |
| K0264 | C3109/C3129–C3136/C3110/C3137 ↔ C3111/C3142/C3143 | G09 / G12 / G13 / G15 | Distinguer précurseur, cellule, localisation, prolongement et matière de la gaine ; ne pas fixer une cinétique de renouvellement ou état microglial à partir de la nomenclature. |
| K0265 | C3144/C3140/C3145/C3147/C3150 ↔ C3007/C3148/C3151 | G12 / G13 / G06 | La myélinisation centrale et périphérique ne partagent pas nécessairement les mêmes cellules et géométries. Vérifier diamètre axonal, diamètre externe, rapport, longueur internodale et mesures de conduction indépendamment. |
| K0266 | C3158–C3170 ↔ C2992/C3007/C3150/C3148 | G12 / G13 / G06 | Distinguer compartiments nodal, paranodal, internodal et espaces périaxonaux. Une densité membranaire ou fente ne fixe pas une conductance ; comparer temps de propagation à distance connue et morphométrie sans déduire une vitesse de la seule géométrie. |

**Preuve candidate** : [V0078 — myéline, morphométrie et conduction](P01_V0078_CONDUCTION_MYELINE_AGE.md) G06/G12/G13 K0265–K0266. Distinguer tissus centraux et périphériques, mesures anatomiques isolées, propagation et réponses composées, signal d'imagerie ; dossier §71.

**État courant : 3170 C (89 initial, 198 aggregate, 2883 deferred), 266 K, 78 V candidates**, 106 registres. TH08 2667/4196 lignes liées, TA2 3198/7113 inchangé. Aucun mécanisme, âge ou code qualifié. J0 reste ouvert.

## 72. Histologie spécialisée : jonctions, tendon et début de la bouche

Relecture officielle TH08 [38](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0038.jpg), [39](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0039.jpg), [40](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0040.jpg), [41](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0041.jpg), [42](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0042.jpg). [Registre](P01_REGISTRE_J0_JONCTIONS_TENDONS_MUQUEUSE_ORALE.tsv) : 49 nouvelles fiches. [f38–40](P01_AUDIT_TH08_H301_H302_FOLIOS038_040.tsv) 77/77 liées et [f41–42](P01_AUDIT_TH08_H303_H304_FOLIOS041_042.tsv) 75/75 liées : 28 lacunes comblées dont deux reprises anatomiques C1350/1351, et 23 lignes préalablement liées affinées avec de nouvelles fiches. 
- H3.01/H3.02 : catégorie jonctions C3171, canal cartilagineux C3172 et aspect gélatineux de moelle C3173, distinct du contexte C0844 et du tissu C2971. Ne pas imposer leur présence dans un organisme adulte sain. Les renvois vers H2.00, le ligament et l'os lamellaire restent tracés sans doubler une matière.
- H3.03 : catégorie des muscles C3174, séparation des feuillets et de l'espace du fuseau, microfibrilles et niveaux d'organisation du tendon, cellules, enveloppes, couches des gaines, formes d'enthèse et couches de la bourse. Les anciens C0530–C0543 sont conservés à leur grain d'agrégat. Les 41 entrées H3.03 (et le renvoi H2.00) du f41 sont liées mais les propriétés fonctionnelles restent ouvertes.
- H3.04 : rubrique digestive C3196, muqueuse orale C1225 au f42 imprimée .00036 avant .00003. Note 71 distingue revêtement, masticatoire et spécialisée ; note 72 sépare les modalités de kératinisation, ni un coefficient commun ni diagnostic. .00005 apparaît deux fois au f42, un C3199. Partie cutanée, vermillon, muqueuse labiale, glandes sébacées C2339 et salivaires C1245 distinctes ; couche de muscle strié jugal, organe juxta-oral et ses couches, zone et corps adipeux jugal. Palais C1350/C1351 réemployés ; couche glandulaire C3219 reliée à C1254 sans en faire une glande. Les deux tables restent ouvertes pour arbitrage de correspondances et de mécanismes.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0267 | C3171/C3172/C3173 ↔ C1004/C1010/C1029/C1053/C1054/C1056/C0844/C0943 | G06 / G10 / G11 / G15 | Distinguer cadre d'articulation, tissus porteurs, canal cartilagineux et moelle ; la présence de canal et l'aspect de moelle exigent une preuve de territoire et d'âge, aucun état pathologique par défaut. |
| K0268 | C3174/C3175/C3176/C3177 ↔ C0530–C0537 | G02 / G06 / G12 / G13 | Distinguer capsule et feuillets, espace du fuseau, fibres intrafusales et signal sensoriel ; mesurer longueur, charge, commande et retour sans assimiler récepteur et fibre motrice. |
| K0269 | C3178–C3195 ↔ C0538–C0543 | G06 / G08 / G09 / G11 / G13 | Distinguer tissu porteur, faisceau, fibre, cellule, enveloppes de glissement, morphologie d'insertion et bourse. Mesurer tension, déplacement et friction sur territoire identifié ; ne pas convertir classe d'enthèse en rigidité ou débit. |
| K0270 | C3197/C3198/C3199/C3200/C3201 ↔ C1120/C1125/C1225/C1226 | G05 / G06 / G09 | Séparer territoire de revêtement, architecture épithéliale et couche masticatoire, différenciation et barrière ; mesurer perméabilité et épaisseur indépendamment. Ne pas injecter une kératinisation pathologique dans le profil sain. |
| K0271 | C3202/C3206/C3209/C3216/C3219 ↔ C1220/C1221/C1245/C1246/C1254/C1350/C1351/C2339 | G05 / G06 / G09 / G13 | Séparer régions labiale, jugale, palatine, glandes salivaires et sébacées, organes juxta-oraux et soutien mécanique. Comparer les territoires sans déduire une fonction sensorielle de la morphologie ou un flux de la couche glandulaire. |

**Preuves candidates** : [V0079 — muqueuses orales et âge](P01_V0079_MUQUEUSES_ORALES_AGE.md) G05/G09, K0270/71 ; [V0080 — tendon, ménisque et âge](P01_V0080_TENDONS_MENISQUES_AGE.md) G06/G11/G15 K0267/69. Dossier §72. Les observables et protocoles demeurent distincts ; aucune norme physiologique ou fonction qualifiée.

**État courant : 3219 C (89 initial, 198 aggregate, 2932 deferred), 271 K, 80 V candidates**, 107 registres. TH08 2695/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 73. Voile palatin, gencive et attaches supra-alvéolaires

Relecture TH08 officielle [43](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0043.jpg) et [44](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0044.jpg). [Registre](P01_REGISTRE_J0_VOILE_GENCIVE_ATTACHES.tsv) : 47 nouvelles fiches. [Relevé f43–44](P01_AUDIT_TH08_H304_FOLIOS043_044.tsv) : 73/73 lignes liées, +47 nouvelles lignes (46 nouvelles fiches et le réemploi anatomique C1352), une ligne existante enrichie avec C3223. Le code .00036 est repris au f43 pour la muqueuse oropharyngée du voile sans créer une seconde muqueuse générique C1225. Faces du voile, muqueuse respiratoire, plan élastique, sous-muqueuse et plan tendino-musculaire distincts ; région glandulaire C1255 conservée.
- Note 73 renvoie à la terminologie histologique gingivale ; note 74 distingue deux lames basales de l'épithélium jonctionnel, interface dentaire et conjonctive. La gencive libre, sillon, épithéliums jonctionnel/sulculaire/oral, région attachée, jonction muco-gingivale et papilles ne sont pas des états équivalents. Les fibres supra-alvéolaires (C3255–C3266) sont des dispositions de tissu à relier au desmodonte, sans présumer une charge ou direction de transfert.
- F44 : les 26 lignes déjà reliées, surtout territoire salivaire, ont été revues. La note 75 précise le domaine d'usage des catégories séreuses et mixtes chez l'humain, ne pas introduire deux classes glandulaires pures supplémentaires ni imposer composition ou flux à partir d'une forme de demi-lune. Les renvois .00016, .00017, .00013 restent les mêmes C1246, C1247, C1245 que f42.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0272 | C3220/C3221/C3222/C3223/C3224/C3225/C3226 ↔ C1352/C1353/C0876/C0435/C1255 | G02 / G05 / G09 / G13 | Distinguer faces, tissus élastiques et plans musculo-tendineux, sécrétion locale et commande de fermeture. Les échanges de l'air et le passage du bol sont des fonctions couplées ; mesurer déplacement, pression, perméabilité et débit séparément. |
| K0273 | C3227/C3228/C3229/C3230/C3234/C3235 ↔ C1008/C1009/C1062 | G05 / G06 / G09 | Cartographier l'attache épithéliale à la dent et l'interface conjonctive séparément ; les deux lames basales n'ont pas la même frontière. Mesurer attache, morphométrie, renouvellement et flux local sans déduire une valeur du terme. |
| K0274 | C3236/C3237/C3241/C3244/C3246/C3249/C3250 ↔ C3197–C3201/C1226 | G05 / G09 | Distinguer sillon, épithéliums jonctionnel/sulculaire/oral, largeur et épaisseur gingivales, papille et frontière muco-gingivale ; vérifier conditions de dentition et exposition. La profondeur de sondage n'est pas une profondeur anatomique directe. |
| K0275 | C3255/C3256–C3266 ↔ C1009/C1008/C1001/C2948/C2949/C3229 | G05 / G06 / G09 | Distinguer orientations, attaches et regroupements supra-alvéolaires du ligament parodontal. Mesurer déformation et charge par site et stade d'éruption ; ne pas assimiler longueur de l'attache, nombre de fibres et résistance mécanique. |

**Preuves candidates** : [V0081 — gencive et dentition](P01_V0081_GENCIVE_DENTITION_AGE.md) G05/G06/G09 K0273–75 ; [V0082 — fermeture vélopharyngée](P01_V0082_FERMETURE_VELOPHARYNGEE_AGE.md) G02/G05/G13 K0272. Dossier §73. Aucune valeur normative ou loi mécanique adoptée, aucun âge ni fonction qualifié.

**État courant : 3266 C (89 initial, 198 aggregate, 2979 deferred), 275 K, 82 V candidates**, 108 registres. TH08 2742/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 74. Dent, émail, dentine et cément

Relecture [TH08 f45](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0045.jpg) et [f46](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0046.jpg). [Registre](P01_REGISTRE_J0_DENT_EMAIL_DENTINE_CEMENT.tsv), [relevé](P01_AUDIT_TH08_H304_FOLIOS045_046.tsv) : 84/84 lignes liées, 59 nouvelles fiches et le renvoi C0908. Les 24 lignes salivaires du f45 restent reliées aux repères C1259–C1280 et autres contextes génériques ; note 76, le corps filamenteux C1268 est un aspect ultrastructural décrit dans les cellules muqueuses humaines, pas une identité moléculaire ni un débit de sécrétion. Les espaces intradentaires ne constituent pas une population tissulaire. Le renvoi minéral générique est conservé sans fusionner les propriétés de trois tissus dentaires. La ligne .02059 porte un intitulé d'émail dans la série cémentaire au f46 ; C3325 conserve cette discordance documentaire, sans dupliquer une structure validée ni corriger la nomenclature par supposition.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0276 | C3267–C3276 ↔ C3227/C3229/C1008/C1009 | G05 / G06 / G09 | Séparer topologie de la dent, chambre, réseau canalaire et lumière du foramen. Mesurer géométrie, échanges neurovasculaires et charge d'appui, sans transformer un espace en tissu. |
| K0277 | C3277–C3290 ↔ C0908/C0405/C1226 | G05 / G06 / G09 / G11 / G15 | Distinguer formation de l'émail, état de maturation, interface et exposition orale. Mesurer densité minérale, profondeur, orientation et dureté ; ni âge civil ni périodicité déduits d'une strie. |
| K0278 | C3291–C3314 ↔ C3271/C3274/C0908 | G05 / G06 / G09 / G11 / G15 | Séparer tubules, remplissage, matrice, prédentine, formes dentinaires et frontières. Mesurer géométrie, fraction minérale et propriétés tissulaires à profondeur et stade connus ; réponse tertiaire non imposée au sain. |
| K0279 | C3315–C3325 ↔ C1009/C3255/C0908 | G05 / G06 / G09 / G11 / G15 | Raccorder cément radiculaire, cellules, lacunes, fibres d'insertion et ligament. Mesurer attache et épaisseur par site ; le repère imprimé discordant .02059 ne constitue pas un compteur annuel. |

**Preuve candidate** : [V0083 — tissus dentaires et âge](P01_V0083_TISSUS_DENTAIRES_AGE.md), G05/G06/G09/G11/G15, K0276–79. Dossier §74. Aucun âge, matériau ou mécanisme qualifié.

**État courant : 3325 C (89 initial, 198 aggregate, 3038 deferred), 279 K, 83 V candidates**, 109 registres. TH08 2802/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 75. Pulpe, desmodonte, odontogenèse et architecture linguale

Relecture [TH08 f47](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0047.jpg) et [f48](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0048.jpg). [Registre](P01_REGISTRE_J0_PULPE_DESMODONTE_ODONTOGENESE_LANGUE.tsv), [relevé](P01_AUDIT_TH08_H304_FOLIOS047_048.tsv) : 83/83 lignes liées, 31 antérieures, 46 nouvelles fiches et 6 réemplois. Le tissu pulpaire, ses territoires coronaires et radiculaires, la bordure cellulaire et le plexus ne sont pas les espaces C3271–C3275. Le renvoi H3.02.00.0.01006 et le ligament parodontal sont raccordés à C1009 ; les dispositions gingivales, dento-alvéolaires et interdentaire ont des limites de recouvrement à vérifier. Notes 77–78 : endodontium, ectodontium et parodontium sont des regroupements, non des stocks additionnels. Les variantes de codes .05012 et .05052 imprimées lors de l'odontogenèse sont conservées et reliées contextuellement aux C3278/C3318, sans corriger en .02012/.02052. La cuticule et la jonction sont raccordées à C3284/C3288 sans doublon. Les 31 lignes déjà reliées du f48 (langue, bourgeons gustatifs, renvois glandulaires, tonsille, isthme) sont maintenues ; distinguer type IV et population basale, feuille et sillon papillaire, épithélium et tissu lymphoïde. Les orientations des fibres de la langue ne sont pas des muscles distincts.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0280 | C3326–C3333 ↔ C3271/C3272/C3274/C3276/C3291/C3294 | G01 / G05 / G09 / G11 / G12 / G13 | Séparer volume pulpaire, densité et nombre de cellules par région, lumière des vaisseaux, débit et innervation. Mesurer dépôt dentinaire et perfusion séparément. |
| K0281 | C3334–C3347 ↔ C1008/C1009/C3255/C3266/C3315/C3324 | G05 / G06 / G09 / G11 | Distinguer attaches, dispositions de fibres, débris épithéliaux et surfaces alvéolaires ; mesurer orientations et déplacement sous charge sans compter deux ligaments identiques. |
| K0282 | C3348/C3349/C3350 ↔ C3277/C3291/C3326/C1009 | G05 / G06 / G09 | Termes de regroupement historiques, limites à documenter ; aucune masse supplémentaire pour un regroupement d'éléments déjà décrits. |
| K0283 | C3351–C3366 ↔ C3278/C3284/C3288/C3318 | G05 / G09 / G11 / G15 | Distinguer stade morphologique, différenciation, marqueur et production de matière. Vérifier type de dent et âges gestationnels indépendants ; ne pas assimiler gaine transitoire au tissu mature. |
| K0284 | C3367–C3371 ↔ C1311/C0537/C0550/C1221/C0435 | G02 / G05 / G06 / G12 / G13 | Mesurer la géométrie croisée, déformation, pression, mouvement de bol, commande et retour séparément ; l'orientation microscopique n'est pas la force ou le mouvement d'un muscle entier. |

**Preuves candidates** : [V0084 — pulpe et odontogenèse](P01_V0084_PULPE_ODONTOGENESE_AGE.md) G01/G05/G09/G11/G12/G15, K0280/83 ; [V0085 — architecture et fonction linguales](P01_V0085_ARCHITECTURE_LINGUALE_AGE.md) G02/G05/G06/G12/G13/G15, K0284. Dossier §75.

**État courant : 3371 C (89 initial, 198 aggregate, 3084 deferred), 284 K, 85 V candidates**, 110 registres. TH08 2854/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code, âge ou mécanisme qualifié. J0 reste ouvert.

## 76. Péritoine, architecture rénale et frontières des systèmes

Relecture [TH08 f55](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0055.jpg), [f56](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0056.jpg), [f57](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0057.jpg), [f58](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0058.jpg), [f59](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0059.jpg) et [f61](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0061.jpg). [Registre](P01_REGISTRE_J0_PERITOINE_ET_ARCHITECTURE_RENALE.tsv). H3.04 f55–56 désormais 69/69 lignes liées (+11 dont C0234 et C0233). Cellules du revêtement, tache laiteuse et fenestration distinctes des compartiments fluides ; les renvois pancréatique endocrine et biliaire/glandulaire sont maintenus. H3.05 f57–59 : 119/119 (+2), catégorie respiratoire non additive et renvoi partagé pharynx C0869, pas de nouveau pharynx ; les liaisons de contexte des autres lignes restent à arbitrer par territoire et grain. H3.06 f61 : 40/40 lignes liées (+29), f62 reste à instruire, 51/83 au total. Note 88 renvoie aux recommandations de nomenclature rénale IUPS ; ne pas fixer les proportions des compartiments. La crête rénale reste un repère nominal à vérifier chez l'humain, et un rayon médullaire est dans le cortex ; classes de longueur et de localisation des néphrons ne constituent pas six populations disjointes. 39 nouvelles fiches et trois réemplois représentant 42 nouvelles lignes liées.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0285 | C3372–C3376 ↔ C0233/C0234/C1112/C1113/C1937/C2020/C2060/C2118 | G03 / G05 / G08 / G09 | Séparer feuillets et espace, architecture de la membrane, épaisseur, composition des liquides et transport transmembranaire. Distinguer surfaces régionales, perméabilité et débit. |
| K0286 | C3377–C3380 ↔ C2973/C2974/C0233/C0234 | G05 / G06 / G07 / G08 / G09 / G10 / G15 | Distinguer trame omentale, stockage adipeux, microvascularisation, amas immunitaire et fenestration. Ne pas déduire un drainage de la seule présence d'une ouverture ; mesurer flux et composition locale. |
| K0287 | C3383–C3391 ↔ C0071/C0074/C0078/C0079/C0236 | G01 / G03 / G04 / G06 / G07 | Séparer enveloppes, lobes, cortex et rayons ; pas de somme de sous-régions qui se recouvrent. Mesurer volume, réserve de tissu et perfusion séparément. |
| K0288 | C3392–C3400 ↔ C0075/C0079/C0080/C0098/C0081/C0108 | G03 / G04 / G09 / G14 | Séparer zones médullaires, collecteurs, interstitium, sortie papillaire et calice. Mesurer géométrie, osmolalité tissulaire, débit collecté et perfusion sans déduire un gradient du nom de la zone. |
| K0289 | C3401–C3410 ↔ C0087/C0088/C0089/C0090/C0094/C0105/C0106 | G01 / G03 / G04 / G15 | Distinguer classe par localisation du corpuscule et classe par longueur de l'anse, sans les rendre exclusives ni les additionner. Géométrie, nombre de néphrons, débit par néphron et filtration totale restent observables séparés. |

**Preuves candidates** : [V0086 — péritoine et omentum selon âge](P01_V0086_PERITOINE_OMENTUM_AGE.md), G03/G05/G07/G08/G09/G10/G15 K0285/86 ; [V0087 — architecture rénale et âge](P01_V0087_ARCHITECTURE_RENALE_AGE.md), G01/G03/G04/G15 K0287–89. Dossier §76. Aucun coefficient ou âge qualifié.

**État courant : 3410 C (89 initial, 198 aggregate, 3123 deferred), 289 K, 87 V candidates**, 111 registres. TH08 2896/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 77. Corpuscule rénal, segments tubulaires et complexe juxtaglomérulaire

Relecture [TH08 f62](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0062.jpg) et [f63](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0063.jpg). [Registre](P01_REGISTRE_J0_CORPUSCULE_SEGMENTS_NEPHRON.tsv). Les 32 lignes sans C du f62 et les 31 du f63 sont maintenant raccordées, 57 nouvelles fiches et 6 réemplois. F61–62 83/83, f63–65 77/97. Podocyte .00020 imprimé deux fois : C0091 unique, contexte capsulaire et contexte barrière ; C0441 espace distinct de C0090 paroi. .00022 renvoie au glomérule C0089, distinct du corpuscule C0088 ; .00027 capillaire individuel. Lames rares et dense sont des descripteurs ultrastructuraux dont interprétation dépend de préparation, pas trois couches de matériau imposées. Renvoi H1.00.01.1.01012 C1138, bordure apicale distincte des replis basolatéraux. S1–S3 ne sont pas automatiquement trois portions géométriques exclusives ; types 1–4 de l'anse à confronter aux observations humaines. TH08 .00062 rattache l'ascendante épaisse au distal droit : ne pas la recompter dans l'anse. Macula densa .1.00066 répétée dans le complexe, C0102 conservé, .1.00067 et .2.00002 reliées à une même fiche cellulaire contextuelle. C0099/C0100 réemployés au collecteur, catégories du connecteur distinguées ; note 89, C0103 cellule granulaire spécialisée de l'appareil juxtaglomérulaire, non assimilée à la myoépithéliale glandulaire. Aucun flux déduit des termes.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0290 | C3411–C3423 ↔ C0088/C0089/C0090/C0091/C0092/C0441–C0445 | G01 / G03 / G09 / G15 | Distinguer front vasculaire, feuillets capsulaires, cellules pariétales/viscérales, mésangium, réseau capillaire, lames décrites selon préparation et frontière de filtration. Mesurer épaisseur, nombre/densité, surface et GFR indépendamment. |
| K0291 | C3424–C3433 ↔ C0093/C1138/C0441 | G03 / G04 / G09 / G15 | Distinguer segments et portions proximales, face luminale et basolatérale, géométrie et polarité ; déterminer conservation de matière, transport et perméabilité par segment sans les déduire d'un relief. |
| K0292 | C3434–C3447 ↔ C0094/C0095/C0096/C0097/C3400/C3401 | G03 / G04 / G09 | Cartographier segments mince/épais, branche descendante/montante, courbure et territoire, types 1–4 non identités transcriptomiques automatiques. Mesurer gradients et flux d'eau/soluté distinctement. |
| K0293 | C3449–C3464 ↔ C0097/C0098/C0099/C0100/C0102 | G03 / G04 / G09 / G14 | Distinguer segment distal contourné, connecteur et collecteurs partagés, populations principales/intercalaires contextuelles, convergences et sortie papillaire. Vérifier transport, polarité et signaux de commande par site ; aucune quantité dupliquée. |
| K0294 | C3448/C3465–C3467 ↔ C0101/C0102/C0103/C0105/C0106 | G01 / G03 / G04 / G14 | Raccorder détection maculaire, signal local, artériole et retour vasculaire ; distinguer cellules granulaires spécialisées et média, mésangium extra et intraglomérulaire. Mesurer apport tubulaire, signal, réponse du débit et filtration séparément ; aucune boucle quantitative déduite. |

**Preuves candidates** : [V0088 — morphométrie glomérulaire et âge](P01_V0088_GLOMERULE_MICROSTRUCTURE_AGE.md), G01/G03/G09/G15 K0290 ; [V0089 — segments tubulaires et transport selon l'âge](P01_V0089_TRANSPORT_TUBULAIRE_AGE.md), G01/G03/G04/G09/G14/G15 K0291–94, dossier §77.

**État courant : 3467 C (89 initial, 198 aggregate, 3180 deferred), 294 K, 89 V candidates**, 112 registres. TH08 2959/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 78. Réseau vasculaire rénal et premiers compartiments folliculaires

Relecture [TH08 f64](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0064.jpg), [f65](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0065.jpg), [f66](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0066.jpg) et [f67](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0067.jpg) pour les renvois répétés. [Registre](P01_REGISTRE_J0_VAISSEAUX_RENAUX_FOLLICULES_OVARIENS.tsv). H306 f63–65 97/97, +20 lignes dont le renvoi urothélial C1133 (vésicule discoïde/fusiforme distincte de la plaque), 19 nouvelles fiches de vascularisation. Le système droit générique C0108 est distingué des composantes artérielle et veineuse ; les classes de faisceaux exigent confirmation humaine, non populations ou débits additifs. Notes 90–91 : statut de muqueuse pyélique selon présence de glandes, architecture musculaire des calices distincte de l'uretère ; note 92 : dénomination historique de glandes para-urétrales féminines, ne pas supposer identité avec prostate masculine. Les 77 lignes antérieures restent liées. H307 f66–67 34/66 (+34, 32 nouvelles fiches, deux rapprochements C0371 et C2411). Les codes .00012, .00016, .00020, .00023, .00028 répétés conservent une fiche avec le contexte de stade (f66 et f67 pour .00012/.00023/.00028). L'ovocyte primaire peut persister à travers des stades folliculaires ; la lignée germinale n'est pas équivalente à un gamète mature (renvoi composite .00003 à la terminologie embryologique, pas d'audit TE2 revendiqué). Les classes folliculaires et les couches/territoires se recouvrent, ne pas en sommer les volumes ou les effectifs. Les 32 entrées f67 restantes sont à traiter séparément.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0295 | C3468–C3475 ↔ C0104/C0105/C0106/C0089/C0074/C0075 | G01 / G03 | Distinguer branches artérielles, afférente, réseau et efférente, trajets capsulaire et médullaire. Mesurer débit et pression par frontière, respecter variantes d'origine ; aucune perfusion tirée du seul diamètre. |
| K0296 | C3475–C3486 ↔ C0107/C0108/C0109/C3392/C3395/C3461–C3464 | G01 / G03 / G04 | Distinguer faisceaux et types morphologiques, plexus, artériole et veinule droite, veines collectrices. Mesurer perfusion locale et échange médullaire eau/soluté/oxygène indépendamment de la topologie. |
| K0297 | C3490–C3497 ↔ C0371/C1112 | G01 / G06 / G09 / G14 / G15 | Séparer feuillet, enveloppe, cortex, médulla, stroma, cellules locales et vascularisation. Mesurer volumes et distribution réelle des follicules par territoire et âge, ne pas déduire une réserve entière d'un fragment. |
| K0298 | C3498–C3510 ↔ C2411/C2842/C2843/C2863 | G09 / G14 / G15 | Distinguer transition folliculaire, maturation ovocytaire et stade méiotique ; classification, taille, nombre de cellules et taux de transition sont distincts. Répétitions des mêmes cellules/enveloppes à mapper sans les additionner. |
| K0299 | C3511–C3518 ↔ C3508/C3509/C0371/C0238 | G01 / G09 / G14 / G15 | Coupler granulosa, thèques, lame basale, antrum, fluide, ovocyte et signal endocrine sans supposer les flux ou le taux de croissance. Mesurer contenu et production/échange par compartiment, distinguer hormone circulante et locale. |

**Preuves candidates** : [V0090 — perfusion rénale régionale](P01_V0090_PERFUSION_RENALE_REGIONALE_AGE.md) G01/G03/G04/G15 K0295/96 ; [V0091 — distribution et maturation folliculaires](P01_V0091_FOLLICULES_OVARIENS_AGE.md) G01/G09/G14/G15 K0297–99. Dossier §78. Aucun paramètre ni profil qualifié.

**État courant : 3518 C (89 initial, 198 aggregate, 3231 deferred), 299 K, 91 V candidates**, 113 registres. TH08 3013/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.

## 79. Follicule mature, tissu lutéal, atrésie et ovogenèse

Relecture visuelle [TH08 f67](https://ifaa.unifr.ch/Public/EntryPage/THH/TH_0067.jpg), [registre](P01_REGISTRE_J0_FOLLICULE_LUTEOGENESE_OVOGENESE.tsv). Les 32 lignes auparavant sans C sont rapprochées : 30 nouvelles fiches et deux réemplois (.00058 méiose I C2843, .00060 ovocyte II C3523 déjà lié en .00035). La cellule stromale thécale .00031 est citée dans le follicule mature et le corps jaune ; conserver les deux contextes sans doubler une population. Les occurrences .00023, .00028 et .00012 déjà liées demeurent. Le cumulus, la corona, la zone pellucide et l'ovocyte sont des éléments différents. Les termes .00049–51 désignent les follicules primaire, secondaire et tertiaire en atrésie, non le follicule primordial ; les types .00052/53 restent des classes histologiques à instruire, pas des trajectoires quantitatives. Note 93 : la dénomination ovum est ambiguë ; la deuxième division n'est pas achevée par la seule présence de l'ovocyte II. Distinguer état arrêté, achèvement méiotique, globules polaires, pronoyaux puis zygote. Le renvoi TE2 est à contrôler ultérieurement, pas une preuve d'audit embryologique. Aucun coefficient ni mécanisme de fertilité clinique.

| Liaison | Participants / repères | Groupes | Contrôle proposé |
|---|---|---|---|
| K0300 | C3519–C3524 ↔ C3504/C3508/C3511/C3512/C3516/C3518 | G01 / G09 / G14 / G15 | Décrire contacts cumulus/corona, zone pellucide, état ovocytaire et modification localisée de paroi. Mesurer séparément stade, morphologie et signal ; ne pas déduire une heure de rupture d'une taille. |
| K0301 | C3525–C3532 ↔ C3512/C3517/C3519/C0371 | G01 / G09 / G10 / G14 / G15 | Distinguer remaniement de la paroi, compartiments sanguin et tissulaire, vascularisation, cellules lutéales et état gestationnel. Mesurer tissu, flux local, concentration et production endocrine séparément ; aucune origine cellulaire déduite d'un marqueur seul. |
| K0302 | C3533–C3541 ↔ C3498/C3503/C3506/C3510/C3527/C2931 | G01 / G09 / G14 / G15 | Séparer régression fonctionnelle et anatomique du corps jaune de l'atrésie avant ovulation. Mesurer marqueurs de mort/renouvellement, stade initial et volumes ; signal de mort cellulaire non vitesse de perte du stock. |
| K0303 | C3542–C3548/C3500/C3523 ↔ C2411/C2842/C2843/C2870/C2872 | G14 / G15 | Raccorder lignée, phases méiotiques, arrêt, globules polaires, état postméiotique et repères historiques de polarité. Contrôler états sur matériel humain, ne pas déduire compétence ou durée physiologique d'un globule polaire ou d'un marquage. |

**Preuves candidates** : [V0092 — remaniement lutéal et atrésie](P01_V0092_LUTEOGENESE_ATRESIE_AGE.md) G01/G09/G10/G14/G15 K0300–302 ; [V0093 — états méiotiques ovocytaires](P01_V0093_OVOGENESE_ETATS_MEIOTIQUES.md) G14/G15 K0303, sans duplication des cohortes V0050/V0091. Dossier §79.

**État courant : 3548 C (89 initial, 198 aggregate, 3261 deferred), 303 K, 93 V candidates**, 114 registres. TH08 3045/4196 lignes liées, TA2 3198/7113 inchangé. Aucun code. J0 reste ouvert.
