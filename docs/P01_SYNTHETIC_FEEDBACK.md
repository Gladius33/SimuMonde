# P01 : comparaison de rétroaction sur compartiment fictif

La commande `simumonde-medical synthetic-feedback` compare le même
compartiment mathématique dans deux branches : entrée ouverte et correction
proportionnelle bornée à partir de la sortie du pas précédent. Ce n’est ni
un modèle d’homéostasie humaine, ni une recommandation pour un appareil ou
un traitement. L’entrée est intégralement inscrite dans le code ; le CLI ne
prend aucun réglage ni donnée patient.

L’excursion limite visée est zéro. Une impulsion d’une seconde dans les
unités fictives du modèle met les deux branches au même état avant retrait
de la perturbation. Les quatre pas suivants ont un facteur de contraction
théorique de 1/2 en entrée ouverte et de 1/4 avec correction, pour les
coefficients de cette fixture uniquement. Le contrôle vérifie les commandes
et excursions de chaque pas, ainsi que l’aire de l’excursion absolue
échantillonnée, par trapèzes. Le pic est identique car la mesure inclut
l’instant commun de retrait de la perturbation. La diminution de l’aire ne
démontre pas une stabilité générale, une intégration continue exacte ni un
bénéfice physiologique.
