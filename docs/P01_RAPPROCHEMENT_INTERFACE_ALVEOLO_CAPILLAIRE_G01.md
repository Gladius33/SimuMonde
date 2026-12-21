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
