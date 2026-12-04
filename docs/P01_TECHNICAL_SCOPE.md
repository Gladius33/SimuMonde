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
