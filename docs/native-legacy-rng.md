# Reprendre le flux aléatoire historique seul

`scripts/export-legacy-rng-state.py` accepte une base historique gelée dont
l'empreinte a été approuvée séparément, ou un couple base/journal v3 épinglé.
Il retourne uniquement la valeur entière canonique du générateur. Le moteur
`simumonde-rng ÉTAT NOMBRE` calcule jusqu'à 4 096 tirages entiers sur 32 bits
et termine par le véritable état de reprise. Avec zéro tirage, il ne change
pas l'état. Aucune sauvegarde historique n'est écrite.

État nul, booléen, valeur non entière ou hors domaine, version inconnue,
capture non conforme ou empreinte modifiée : pas de projection. Le résultat
n'est ni une reprise du Monde, ni une reprise de la séquence de décisions qui
consommaient les tirages, ni un mécanisme cryptographique.
