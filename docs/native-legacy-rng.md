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

Pour reprendre les tirages dans un **scénario neuf** sous Linux avec
`seed-scenario-from-legacy-rng.py`, fournir la capture épinglée, un plan
explicite et son SHA-256, ainsi que le pas choisi. Sans destination, la
commande affiche un plan canonique et ne lance pas le moteur. Après revue,
fournir son empreinte brute via `--reviewed-seed-plan-sha256`, une destination
neuve et les octets épinglés de `simumonde-scenario` via `--native` et
`--native-sha256`. Le moteur contrôle le plan et relit le point zéro avant
publication sans écrasement. Cette opération continue le flux aléatoire,
pas le temps, les registres, le Monde ni les décisions de la simulation
ancienne.
