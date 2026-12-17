# P01 — Cartographie de l’organisme et ordre de développement

Statut : **J0 en cours, carte de haut niveau à relire**. Les lignes ci-dessous sont une décomposition d’ingénierie, pas un inventaire terme à terme achevé, une liste de capacités implémentées ni un modèle clinique. Le P01 technique et ses compteurs restent distincts de ce programme de recherche.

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
