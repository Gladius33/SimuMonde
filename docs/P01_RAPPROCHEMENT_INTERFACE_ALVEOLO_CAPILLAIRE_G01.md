# J0 · G01 : du repère histologique à la mesure à l’interface air–sang

État : **correspondances proposées**, identifiants vérifiés à l’instantané `14cc395`. Aucune décision de représentation approuvée, aucune nouvelle fiche C ni liaison K. Les statuts logiciels restent `NON_EVALUE`.

| Objet à ne compter qu’une fois | Source dans les relevés TH08 | Raccord au registre | Ce que le relevé ne prouve pas |
|---|---|---|---|
| Unité alvéolaire, distincte de l’air qu’elle contient | `H3.05.02.0.00026` ([folio 59](P01_AUDIT_TH08_H305_FOLIOS057_059.tsv)) ; `00033` ([folio 60](P01_AUDIT_TH08_H305_FOLIO060.tsv)) pour la séparation entre unités | C0045 / K0003, côté ventilatoire de K0004 | Un septum ne représente pas une alvéole, et le débit à la bouche ne donne pas un volume alvéolaire local. |
| Frontière entre les deux milieux | `H3.05.02.0.00037` ; `00038–00040` pour ses composantes ([folio 60](P01_AUDIT_TH08_H305_FOLIO060.tsv)) | C0049 / K0004 ; C0050 pour l’épithélium, C0023 pour le côté vasculaire | Les couches ne sont pas des compartiments sanguins et ne justifient pas plusieurs flux indépendants comptés en parallèle. |
| Lit perfusé, distinct du tissu qui le borde | `H3.09.02.0.02001–02009` ([folio 87](P01_AUDIT_TH08_H309_FOLIO087.tsv)), repères génériques, non équivalence spécifique pulmonaire | C0023 / K0002 et K0006 ; la cible est précisée par le contexte de C0049 | Un type capillaire générique ne fournit pas la topologie pulmonaire ni la perméabilité. Les débits d’air et de sang ne sont pas interchangeables. |
| Oxygène transporté dans le sang du lit | [Registre C0054–C0056](P01_REGISTRE_J0_CARDIORESPIRATOIRE.tsv), sans assignation forcée d’un code TH08 respiratoire | K0005 : plasma, érythrocytes et hémoglobine comme composante des érythrocytes | Saturation, pression partielle et quantité d’oxygène ne sont pas la même mesure. La saturation seule ne valide ni transfert total ni débit sanguin. |

## Règle de lecture des preuves

- [V0022](P01_V0022_EFFORT_GRADUE_VENTILATION_DEBIT_ECHANGES.md) et [V0023](P01_V0023_EFFORT_GRADUE_VARIATIONS_AGE.md) apportent des références d’effort, pas une validation de K0004. Même lorsque ventilation, débit cardiaque et échanges sont mesurés dans une même étude, ces observables ne mesurent pas directement le transfert alvéolo-capillaire local.
- [V0024](P01_VARIATIONS_SAINES_AGE_J0.md) repère la saturation préductale et la fréquence à la naissance. Ni l’une ni l’autre ne démontre la ventilation, la perfusion pulmonaire ou la fermeture du canal artériel. Ce profil ne se déduit pas d’un adulte redimensionné.
- Prochaine vérification : établir, pour chaque référence sur l’adulte sain, quelles grandeurs sont mesurées ensemble, à quel endroit et à quel rythme ; indiquer celles qui sont estimées ou absentes. Une référence insuffisante ne clôt pas le contrôle.

Ce rapprochement couvre une frontière et ses raccordements, pas tout G01, ni la boucle G01/G02, ni J0.

## Audit comparatif des mesures à l’effort chez l’adulte

Les résumés primaires ci-dessous renseignent ce qui a été recueilli **chez les mêmes participants**. Ils ne donnent pas accès aux séries individuelles ni aux paramètres d’alignement nécessaires à une qualification numérique.

| Source | Provenance et cadence déclarées | Usage documentaire | Refus explicite |
|---|---|---|---|
| [Miyamoto et al., 1982](https://pubmed.ncbi.nlm.nih.gov/7096144/) | Signaux respiratoires par respiration et grandeurs circulatoires une fois par 20 cycles cardiaques, par deux systèmes distincts. Le débit cardiaque est estimé par cardiographie d’impédance. Les gaz télé-expiratoires, la ventilation minute, la consommation d’O₂ et la production de CO₂ sont des observables rapportées du même protocole. | Candidat principal pour comparer séparément les réponses ventilatoire et circulatoire au début et à la fin de la charge, à l’échelle des fenêtres de la publication. | Rééchantillonner le débit à chaque respiration ne crée pas une observation à cette cadence. Les gaz télé-expiratoires ne deviennent ni mesure artérielle ni mesure locale au capillaire. |
| [Perrey et al., 2003](https://pubmed.ncbi.nlm.nih.gov/12825336/) | CO estimé en continu par cardiographie d’impédance ; VO₂ par respiration. Les deux exercices sont séparés par une récupération active. | Comparateur distinct pour le couple débit cardiaque–consommation d’O₂ lorsqu’il existe un effort préalable. La valeur de départ du second effort ne doit pas être ramenée au repos initial. | Ne pas joindre sa série à celle de Miyamoto : pas de série de ventilation minute exploitable attestée par le résumé, et pas de confirmation d’une mesure locale à la frontière C0049. |

**Décision proposée pour le premier contrôle** : commencer par comparer des observables globales, en conservant fenêtre, unité et méthode de chaque série. Tant qu’un horodatage commun, une mesure indépendante et les données de référence ne sont pas établis, ne pas qualifier le retard entre signaux ni déclarer K0004 vérifié. Cette section ne crée aucune nouvelle fiche V, aucun seuil d’acceptation, et ne classe aucun profil d’âge comme qualifié.

## Contrôle J0 : quatre observables à garder séparés autour de l’alvéole

Ce raccord complète le relevé [TE2 3600–3646](P01_AUDIT_TE2_STADES_PULMONAIRES_3600_3646.tsv) et les [preuves candidates V0035–V0038](P01_CARTOGRAPHIE_ORGANISME.md#39-v0035--premières-respirations--aération-et-répartition-de-lair-pas-perfusion). Il ne crée ni fiche C ni liaison K. Les axes **stade morphologique** et **état de ventilation** sont indépendants dans le registre : un identifiant anatomique ne fixe ni le contenu instantané de la cavité ni une date de passage d’un état à l’autre.

| Question à instruire | Trace dans le registre | Mesure pertinente à ce stade | Assimilation à refuser |
|---|---|---|---|
| Quelles unités distingue-t-on et combien en compte-t-on ? | TE2 3635 est reporté (forme primitive) ; 3641 est reporté (sac) ; 3642 est rapproché du conduit C0044 ; 3643 est rapproché de l’unité C0045. TH08 distingue également l’alvéole de sa cloison dans les folios 59–60. | V0037 : estimation anatomique par stéréologie, et comparaison distincte de dimensions par IRM. | Compter un conduit, un sac ou un septum comme une alvéole ; remplacer un comptage par un volume ou un marqueur d’IRM. |
| Où l’air arrive-t-il et à quel moment ? | C0044–C0045 / K0003 ; G02/K0009 pour la mécanique qui produit le mouvement. | V0035 : distribution d’un marqueur relatif d’aération pendant les premières respirations. V0036 : pression et volume à la bouche dans un même cycle. | Convertir l’impédance en mL sans étalonnage ni conclure à la clairance du liquide à partir du seul signal d’air. |
| Quel volume gazeux reste en fin d’expiration ? | Grandeur de l’état ventilatoire ; ne pas créer un deuxième C0045 pour le même objet anatomique. | V0036 borne la première expiration ; V0038 décrit la mesure après transition et les effets possibles de la méthode. | Confondre volume résiduel de fin de cycle, volume courant ou volume alvéolaire local ; combiner des cohortes comme une trajectoire suivie. |
| Quel passage existe entre air et sang ? | C0049/K0004. C0051 et C0052 (cellules) distinctes de C0053 (produit), conformément aux rapprochements TE2 3644–3646 ; le produit n’est pas un flux sanguin. | Il reste à identifier un contrôle indépendant du transfert local. V0035–V0038 ne livrent pas cette mesure. | Déduire oxygénation ou débit local d’une présence cellulaire, d’un changement de volume, de l’aération ou du nombre d’unités. |

Pour fermer ce contrôle plus tard, demander au modèle de produire la grandeur correspondant à l’instrument, dans sa fenêtre et ses unités, ou déclarer la comparaison indisponible. Aucune conversion par défaut, aucune période saine qualifiée, aucune loi d’âge ni décision de représentation approuvée.
