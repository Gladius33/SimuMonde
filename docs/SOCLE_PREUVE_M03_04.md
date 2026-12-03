# Preuve M03-04 : trajets et fret sur les deux variantes territoriales

**Critère de la grille** : exercer le même réseau pour trajets et flux
logistiques sur les variantes territoriales historiques retenues, avec reprise
et écarts recensés. Les deux variantes retenues et vérifiées sont **Base**
et **Est** du catalogue v0.4.126. Le code qualifié est fusionné dans
[le lot 431–433](https://github.com/Gladius33/SimuMonde/pull/188).

| Variante | Même graphe, flux observés et reprise |
| --- | --- |
| Base, sans marché Est | Vers le Centre : `10,1,6,7` devient `10,1,2,7` ; le fret dévie par `10,1,2,7,6`. L'isolement laisse deux unités à la ferme puis la réouverture permet une livraison de quatre. La continuation restaure un trajet en cours, ne débite qu'un achat et conserve 26 unités monétaires synthétiques. Aucune activité ou caisse Est. |
| Extension Est | Les deux résidents suivent les chemins réels vers le Centre et l’Est. La fermeture impose le détour à l’Est ; une autre coupure retient la récolte. À la réouverture, le fret emprunte le même graphe et livre les deux marchés. La restauration du fichier joint reprend le déplacement et donne le même résultat final qu’en continu, avec une vente par marché et 52 unités monétaires conservées. |

Le [catalogue](native-historical-geography.md), les petites traces v0.4.126
et les [parcours reproductibles](native-paired-market-demo.md) indiquent les
observations de référence et les commandes natives. Les tests de processus
reprennent les cas Base et Est sur le même moteur de graphe, vérifient les
frontières d'autorité, la reprise et l'égalité en octets après découpage, et
sont qualifiés sur Linux, Windows et macOS par la
[CI 47150642517](https://github.com/Gladius33/SimuMonde/actions/runs/47150642517)
sur l'arbre exact de fusion.

**Écarts** : départs synthétiques et intentions alimentaires explicites,
périodes natives bornées, aucune prétention de reproduire le choix autonome
de toutes les destinations, les frais externes ou le cycle économique global.
Le fichier joint ne reprend pas tout le monde, et les anciens tests historiques
associés restent comptés comme preuves partielles là où leurs autres assertions
ne sont pas satisfaites. Cette preuve ne ferme pas M04-03, M06-02, ni M07-01.
