# P01 : décision technique pour les premiers modèles isolés

Statut : proposition de conception, avant implémentation et vérification.
Portée : modèle adulte fictif, recherche et démonstration logicielle. Cette
note ne vaut ni validation clinique ni autorisation de réutiliser des modèles,
des données ou du code tiers.

## Références comparées et choix

| Référence primaire | Utilité pour les lots suivants | Incorporation |
| --- | --- | --- |
| [Pulse, circuits](https://pulse.kitware.com/_circuit_methodology.html) et [méthode système](https://pulse.kitware.com/_system_methodology.html) | Comparer les frontières et la séparation état/transferts/observation ; la documentation décrit des circuits compartimentaux et un passage alvéolaire. | Pas de code, d'équations propres au produit, de constantes ni de données repris. |
| [Physiome, modèle Windkessel](https://models.physiomeproject.org/exposure/403a32161a0d8759da4c74c6fc7e7abe) | Référence d'architecture pour un éventuel comparateur cardiovasculaire ; ne pas assimiler un cas simple à un cœur entier. | Pas de fichier CellML ni de paramètres importés ; portée et droits à vérifier pour toute comparaison exécutable. |
| [LLNL, CVODE](https://computing.llnl.gov/projects/sundials/cvode) | Candidat de référence pour de futures équations couplées ; l'amener seulement si le cas nécessite un solveur de cette classe. | Pas de dépendance ; intérêt, version, chaîne de compilation et droits à instruire avant adoption. |

La première marche doit être **deux modèles mathématiques propres au dépôt**,
gardés séparés et alimentés par des unités synthétiques documentées.
Commencer par des sous-problèmes linéaires ayant une solution analytique :
cela permet une comparaison numérique indépendante avant tout couplage.
Ne pas présenter les sorties comme des mesures humaines. Une comparaison
scientifique distribuable, les plages physiologiques et la calibration sont
des chantiers séparés ; cette note ne prétend pas les avoir accomplis.

## Frontières et critères mesurables

1. Le module cardiovasculaire isolé ouvre une analogie compartimentale
   de redistribution avec quantité conservée ; le module respiratoire
   isolé ouvre un compartiment de ventilation avec entrée et sortie
   comptabilisées. Ne pas les livrer comme modèles complets.
2. Chaque modèle expose des types d'unités propres et une observation
   dérivée minimale. L'état propriétaire n'est pas muté si un pas,
   paramètre ou résultat est non représentable. Refuser les grandeurs
   non finies ou hors contrat : pas de correction silencieuse.
3. Vérifier équilibre, variation monotone sur un cas analytique, quantité
   ou bilan selon le contrat, et effet de la subdivision du pas avec
   le même temps total. Fixer la tolérance avant comparaison et préciser
   si elle couvre les arrondis ou l'erreur de méthode.
4. Le couplage viendra ensuite, explicitement et avec échanges typés.
   Une observation réservée au modèle absent est une erreur de capacité,
   pas une valeur nulle. L'horloge et l'identité restent communes ; aucun
   état économique, données réelles ou interface graphique.

Chaque PR de modèle apportera les équations effectivement implémentées,
hypothèses, unités, valeurs de test fictives, tolérances, budget numérique
et résultats exécutés. Aucun résultat de performance ou de fidélité
n'est encore revendiqué dans cette proposition.

## Premier contrat d’assemblage passif

Le propriétaire commun publie la respiration, le réservoir artériel et les
stocks d’échange après la réussite de toutes les étapes, sur une frontière de
temps entière unique. Chaque composant doit être fourni explicitement. Les
stocks en nanomoles échangent une quantité proposée par l’appelant et la
conservent exactement. Cette interface n’infère **aucun** transfert des
pressions, débits ou volumes : ce n’est ni une loi d’échange pulmonaire
calibrée ni une simulation physiologique couplée complète. Les tests exercent
en particulier un rejet tardif de l’échange, suivi d’une reprise exacte, et le
refus d’une capacité absente.

## Échange calculé entre deux volumes fictifs

Le mode calculé conserve le mode prescrit comme contrôle distinct. Il résout
d’abord les deux mécaniques, puis fige les volumes de fin de pas : volume
d’air de base plus excursion respiratoire, volume de fluide de base plus
stockage artériel converti en litres. Pour deux compartiments bien mélangés,
le flux modèle est orienté par leur différence de concentration et intégré
analytiquement avec une conductance fictive. Le transfert entier est arrondi
à la baisse sans dépassement, puis la publication reste atomique.

Cette composition est une approximation à volumes figés sur la phase
d’échange : l’égalité entre un pas et une subdivision arbitraire n’est pas
promise. Elle ne modélise ni l’hémoglobine, ni une diffusion pulmonaire
calibrée, ni un état patient. La fixture montre une absence d’échange à
l’équilibre puis deux transferts de sens opposés ; les preuves couvrent
aussi l’effet indépendant des deux volumes et la conservation des stocks.

## Registre abstrait de trois compartiments

Les identifiants stables `air-store`, `liquid-drive-store` et
`liquid-return-store` décrivent le modèle, pas des organes. Les deux
liens dirigés de circulation redistribuent le volume liquide sans perte.
Seul le compartiment liquide côté entraînement échange le traceur
inerte avec l'air. Aucune adresse de tissu, gaz réel, saturation ou
rétroaction du traceur n'est déduite de ce graphe.

La commande `named-inert-exchange` compare le même état initial, le
même volume d'air et la même conductance, avec et sans redistribution
liquide. Le volume du côté entraînement à **la fin** du palier s'élève
de 1 à 2 L fictifs dans la branche redistribuée. La quantité calculée
puis appliquée passe de 12 à 20 nmol, avec 123 nmol conservés dans
chaque branche. Le temps et les deux états ne publient qu'après
validation de toute la chaîne. C'est une approximation séquentielle à
volumes figés pour l'échange ; elle ne prétend pas intégrer deux lois
couplées en temps continu ni établir une anatomie humaine.

Pour rejouer les commandes maintenues dans ce démonstrateur :
`simumonde-medical named-exchange-run` exécute la trace complète,
`simumonde-medical named-exchange-save 1 checkpoint.bin` publie un
nouveau fichier après le premier pas, et
`simumonde-medical named-exchange-resume checkpoint.bin` affiche le
reste dans un nouveau processus. Le point 2 se teste de la même façon.
Le fichier n'est ni remplacé ni modifié par la reprise. La validation
compare les octets à ceux du préfixe calculé de la même fixture : ni
authentification, ni garantie interversion, ni données médicales.

## Charge artérielle à trois éléments (décision du 4 décembre 2026)

Le dispositif analogique publié par [Westerhof, Elzinga et Sipkema,
1971](https://pubmed.ncbi.nlm.nih.gov/5117196/) motive l'ajout d'un
élément proximal au réservoir RC existant. Nous réutilisons le solveur
du dépôt, sans importer de code, paramètres, courbes ou données. Ne
pas introduire le terme inertiel ou un solveur distribué à ce stade :
ce cas n'évalue ni propagation ni réflexions d'onde.

Le débit est imposé sur chaque palier. Le réservoir garde son bilan
et sa pression continue ; l'entrée lue vaut pression du réservoir
plus `Z × débit imposé`. La pression d'entrée peut donc sauter entre
deux paliers sans apparition d'un saut de volume. À `Z=0`, la
pression d’entrée du modèle se réduit à celle du réservoir.

`simumonde-medical arterial-rcr-cycle` calcule le stockage de départ
qui se reproduit après deux paliers, sans pré-simulation cachée.
L'exemple inventé passe de 8/3 à 16/3 puis à 8/3 mL, sans dérive du
bilan de cycle. Les valeurs sont choisies pour obtenir une demi-vie
algébrique simple et un saut proximal vérifiable ; elles ne
représentent pas des valeurs humaines ni des observations cliniques.
L'équilibre et le bilan de cette fixture sont une comparaison
analytique, pas une calibration ni une validation physiologique.

## Deux compartiments respiratoires parallèles (4 décembre 2026)

[Otis et al., 1956](https://pubmed.ncbi.nlm.nih.gov/13286206/) est la
référence conceptuelle pour distinguer des temps de réponse régionaux.
Notre représentation ne reprend aucune courbe, donnée, valeur anatomique
ni réglage de dispositif. Elle réutilise deux solveurs RC du dépôt et
leur applique une frontière de pression commune, idéale et imposée.

`simumonde-medical parallel-respiration` démontre qu'un débit net nul
à la fin d'un palier ne signifie pas que les deux branches ont un débit
nul. Pour cette fixture entièrement inventée, les débits instantanés
des branches valent respectivement −ln(2)/8 et +ln(2)/8 L/s alors que
le bilan net vaut zéro, à la tolérance d'arrondi. Les déplacements
intégrés restent distincts des débits de fin de pas. Ni mouvement de
molécules, ni diffusion, anatomie, ventilation réelle, sécurité de
dispositif ou conclusion clinique ne sont déduits.

## Jointure causale des deux modèles (fiction logicielle)

`simumonde-medical synthetic-cardiorespiratory` compare deux copies des
mêmes modèles et les mêmes entrées. Dans une seule branche, la somme
positive des excursions des deux compartiments à la frontière **déjà
commise** diminue, avec plafonnement, le débit imposé au réservoir pour
le palier suivant. Les deux états et leur horloge ne publient qu'après
réussite des deux transitions. La première sortie des deux branches est
identique ; au second palier la branche liée reçoit un débit inférieur de
2 mL/s et le bilan du réservoir change, tandis que les sorties régionales
restent identiques. La valeur de fin du palier n'agit jamais sur ce même
palier.

Cette loi de couplage est choisie pour éprouver l'interface et la causalité.
Elle n'est **pas** un modèle de pression intrathoracique, de réponse
cardio-respiratoire humaine, de pathologie ou de prise en charge.
