# P01 : périmètre et provenance de la démonstration autonome

**Identité du modèle :** `p01-passive-boundaries-v1`, dossier du 4 décembre
2026. **Statut :** démonstration logicielle, pas simulateur clinique. Le
sujet `sim-adult-demo-01` est une étiquette adulte fictive, pas un patient
numérique paramétré ou une représentation d’une personne. L’étiquette ne
renseigne aucune caractéristique médicale.

## Entrées, état et observations

| Frontière | Entrées | État et sorties synthétiques |
| --- | --- | --- |
| Mécanique respiratoire seule | Durée entière en ms, pression relative en cmH₂O, résistance et compliance constantes au pas | Excursion du volume en L, pression alvéolaire du modèle, débit et déplacement calculés. |
| Réservoir artériel seul | Durée, entrée hydraulique en mL/s, référence aval en mmHg, résistance et compliance | Stockage excédentaire en mL, pression relative/amont en mmHg, débit et bilan de volume. |
| Échange passif | Durée, volumes d’air et de fluide strictement positifs, conductance, stocks non négatifs | Transfert typé dans un sens ou l’autre entre deux stocks fictifs en nmol ; conservation exacte du total. |
| Assemblage | Les commandes ci-dessus et un ordre explicite des pas ; programme ASCII court si utilisé depuis le terminal | Trace TSV versionnée : temps, commandes réellement appliquées, états calculés et inventaires. Aucun capteur réel, seuil clinique ou interprétation médicale. |

Les deux mécaniques, linéaires, sont résolues pour une entrée maintenue. Le
couplage emploie les volumes de **fin de pas**, suppose les deux stocks
homogènes et tronque le transfert à l’entier inférieur. Cette séparation
ne garantit pas qu’une subdivision reproduit le même résultat à volumes
variables, ni qu’un transfert sous-nanomolaire s’accumule. Les données
et les grandeurs sont rejetées si elles dépassent le contrat numérique ;
ces bornes d’implémentation ne constituent pas des plages physiologiques.

## Preuves et limites

- [Cas isolés](P01_REFERENCE_CASES.md) : comparaison d’observations
  avec des solutions analytiques, contrôle de tolérance ciblé.
- [Cas assemblé](P01_COUPLED_VERIFICATION.md) : oracle indépendant avec
  conservation exacte, transfert signé et limite de quantification sur
  une seule trajectoire de référence.
- [Installation](P01_RUNTIME_RECIPIENT.md) et [mesures](P01_BENCHMARK.md) :
  preuves techniques bornées à leurs cibles, versions et charges.
- [Entrées libres bornées](P01_AUTHORED_BOUNDARIES.md) : changement
  synthétique d’entrées, pas traitement. La reprise de programme exige les
  mêmes octets d’entrée et vérifie exactement la frontière du préfixe.
  Les échanges interversions ne sont pas garantis.
- [Comparaison d’un changement et déclencheur](P01_AUTHORED_BOUNDARIES.md#comparer-un-changement-dentrée) :
  une seule commande d’un palier synthétique peut être remplacée. Le
  préfixe et les stocks sont vérifiés. Le déclencheur ne se base que
  sur un pas déjà terminé et ne choisit que le palier suivant.
- [Comparaison de rétroaction synthétique](P01_SYNTHETIC_FEEDBACK.md) :
  même compartiment et mêmes conditions dans les deux branches, contrôle
  d’une récurrence mathématique bornée, pas de compensation humaine.
- [Vue échantillonnée](P01_AUTHORED_BOUNDARIES.md#vue-échantillonnée) :
  dernière mesure mécanique calculée, sans interpolation ni accès au futur.
  Une mesure non modélisée reste indisponible, par exemple la saturation
  en oxygène ; aucun inventaire interne ne la remplace.
- Pas de cœur complet, anatomie détaillée, boucle de
  compensation physiologique, hémoglobine, pathologie, prescription,
  intervention médicale ou vitaux interprétables cliniquement. Aucune
  validation, calibration ou performance clinique, aucun dossier patient.
  La [cible P01](P01_MEDICAL_ENGINE.md) décrit des travaux supplémentaires.

## Provenance et redistribution

Équations élémentaires, implémentation Rust et exemples synthétiques propres
à cette tranche du dépôt. Le [dossier de choix](P01_FIRST_MODELS_ADR.md)
identifie les références comparées, sans incorporation de fichiers modèles,
de constantes propriétaires, de code tiers, de cohortes ni d’atlas. Le
paquet médical n’a aucune dépendance Cargo de domaine ou de tiers ; le
compilateur et la bibliothèque standard restent des outils de construction
à distinguer du contenu scientifique. L’origine et les conditions propres
à tout nouvel apport devront être vérifiées séparément.

Ce dossier ne choisit pas de licence, n’accorde aucun droit de diffusion
et ne déclenche aucune publication. Les conditions de redistribution, la
décision du propriétaire et la remise d’un lot identifié doivent être
consignées séparément.

## Périmètres distincts des nouvelles mécaniques

| Variante logicielle | Ce qu’elle vérifie | Ce qu’elle ne représente pas |
| --- | --- | --- |
| Référence RCR et régions respiratoires | Réponses passives et vérification analytique de phase ; certains assemblages emploient une politique de couplage artificielle, identifiée comme telle. | Un cœur, une estimation de pression chez une personne ou une validation clinique. |
| Pression extérieure commune imposée | Les pressions de jauge et les différences utilisées par l’air et par le liquide ; conservation de la paire fermée ; retour à l’état périodique pour deux paliers. | Une pression déduite d’un appareil ou une assimilation de constantes d’un adulte. |
| Paroi commune dérivée des excursions | Une loi linéaire de compliance pour les deux régions d’air. Le liquide reçoit un échantillon de la pression initiale de chaque phase, sans action en retour. La résolution et son écart face à une solution continue sont vérifiés dans un banc symétrique. | Un calcul des gaz du sang, une saturation, une boucle cardio-pulmonaire complète ou une précision générale. |
| Retour indépendant dans la paire fermée | L’écart entre débit passif, retour imposé et transfert net, avec même volume total et une horloge partagée. | Une pompe réelle, les valves, le muscle cardiaque, la commande autonome ou l’inférence clinique. |
| Couplage réciproque par occupation de la même enceinte | La modification du volume liquide, convertie en L, participe à la pression de paroi au pas suivant. Chaque mécanique reçoit une valeur issue d’un état déjà engagé ; la paire conserve le stock. | Un solveur entièrement implicite couplé, un bilan d’énergie démontré ou un système cardio-pulmonaire validé. |

Le modèle de paroi et la notion de référence extravasculaire sont des
principes scientifiques documentés, pas un portage des modèles publiés :
[Ben-Tal, 2006](https://pubmed.ncbi.nlm.nih.gov/16038941/) et
[Albanese et al., 2016](https://pubmed.ncbi.nlm.nih.gov/26683899/).
Aucune donnée de patient ni constante d’une cohorte ne sont incorporées.
Voir [les commandes offline et leurs limites](P01_RUNTIME_RECIPIENT.md).

**Limites de la revue.** Les contrôles les plus récents s’appliquent aux
révisions et aux cibles testées, pas à tout fichier de scénario ni à un autre
modèle. Une entrée mathématiquement invalide est refusée plutôt que coupée
en silence. Un fichier d’état valide n’authentifie pas son origine. La
reproductibilité du logiciel, les contrôles numériques, la pertinence
physiologique et l’autorisation de remise sont quatre éléments séparés.
Ce document ne ferme pas la porte P01-12, ne change pas la feuille de route et
ne constitue pas une décision de remise.

### Vérification numérique locale du sous-système métabolique fictif

Le kit d’étude facultatif propose la commande `topp-reference-json.py solve`
pour une entrée JSON déclarée, avec ses empreintes de kit, révision et
document, sans module Python natif, modèle XML ou moteur RoadRunner externe.
Deux intégrations RK4 à 1 000 et 2 000 sous-pas par jour du modèle observent
la grille demandée. Si elles ne concordent pas à 0,00001 sur chaque grandeur
échantillonnée, une seule nouvelle comparaison à 2 000 et 4 000 sous-pas
est permise. Sans accord, la trace est refusée. La sortie indique les
résolutions retenues et l’écart maximal constaté par grandeur et par branche ;
ce n’est ni une borne d’erreur globale, ni une incertitude clinique. Les
résultats du moteur externe doivent désormais respecter les deux
comparaisons numériques. Il n’y a jamais de repli implicite de `run` vers
`solve` et la trace locale n’est pas un reçu d’exécution native.

### Comparaison synthétique avec des grilles différentes

`joint-passive-work-compare-common` part du même enregistrement mécanique et
vérifie que les entrées avant cette frontière sont numériquement identiques.
Les deux programmes passifs peuvent ensuite employer des pas différents,
mais doivent finir au même instant. Le résultat ne retient que leurs fins de
pas communes, sans interpolation ni raccourcissement. Le travail et les
pertes sont cumulés séparément depuis la bifurcation, sur tous les pas de
chaque branche, même ceux sans correspondance. Les nombres de fins de pas
écartées sont explicites. Le mode strict à grille identique reste inchangé.

La différence entre deux branches peut provenir de la discrétisation
numérique. Ce test ne compare ni traitements réels, ni patients, ni moteurs
externes, et ne classe aucun résultat. Il ne valide aucun critère de
qualification supplémentaire.
