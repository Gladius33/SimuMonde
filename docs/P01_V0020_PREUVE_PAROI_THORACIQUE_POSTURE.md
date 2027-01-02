# V0020 — Respiration calme : posture, paroi thoracique et ventilation

**J0 · G02, interface avec G01 · référence candidate, non qualifiée.** Aucun code, aucune donnée individuelle importée. Ce dossier relie l’inventaire [osseux](P01_AUDIT_TA2_CH02_SQUELETTE_THORACIQUE.tsv) et celui des [jonctions](P01_AUDIT_TA2_CH03_JONCTIONS_THORAX.tsv) à un contrôle fonctionnel ; il ne valide ni une loi articulaire, ni un moteur.

## Entrées et sorties à distinguer

| Niveau | Observable proposée | Ne démontre pas à lui seul |
|---|---|---|
| Géométrie | Déplacement régional de la surface thoraco-abdominale, à posture et côté identifiés | Angle de chaque côte, force du diaphragme ou pression |
| Variation de volume | Variation du volume calculé à partir de la paroi externe, par compartiment et globalement | Volume pulmonaire absolu ou ventilation alvéolaire |
| Échange d’air | Variation de volume respiratoire mesurée par spirométrie sur des cycles appariés | Échanges gazeux, perfusion ou débit cardiaque |

Sens du rapprochement envisagé : **position du corps et mécanique de paroi → mouvement régional et variation du volume thoraco-abdominal → comparaison avec l’air mesuré**, sans imposer la sortie du modèle à partir des courbes de référence. Une mesure de surface seule ne départage pas les mécanismes internes.

## Références primaires et bornes

- [Mesures en décubitus dorsal et latéral chez des sujets sains, PMID 24418356](https://pubmed.ncbi.nlm.nih.gov/24418356/) : pléthysmographie optoélectronique pendant la respiration calme en décubitus dorsal puis latéral droit et gauche selon le protocole ; contrôle spirométrique chez dix sujets. En latéral, les auteurs constatent moins de variation de volume du côté en appui que du côté opposé. C’est une comparaison par posture, pas une constante valable pour chaque individu.
- [Comparaison dorsale, latérale droite et assise chez quinze hommes adultes sains](https://www.jstage.jst.go.jp/article/jpts/29/1/29_jpts-2016-774/_article/-char/en) : la forme et les mouvements de la paroi changent avec la posture. Ne pas appairer les individus ni les volumes des deux études. Cette seconde étude n’établit pas à elle seule une validation croisée par spirométrie.

À fermer avant qualification : vérifier accès aux séries, droits de réutilisation, définition des compartiments, position, synchronisation respiration par respiration et variabilité. Fixer ensuite une règle de comparaison au niveau réellement observable. Ne pas inventer une tolérance, élargir à d’autres âges ni conclure à un effet clinique.
