# Mesure CPU/RAM du socle sur un scénario Central composé

Cette preuve accompagne M07-03 dans le registre d'acceptation. Le scénario
est un cas synthétique borné, avec vraie horloge, déplacement, admission,
paie, fourniture, achat et sauvegarde dans le propriétaire régional natif.
Il permet de surveiller une charge composée au lieu de mesurer un compteur
vide. Il ne couvre ni le monde entier, ni la charge clinique, ni le matériel
de Sébastien.

## Configuration et protocole

- Linux x86_64, hôte AMD EPYC 9V74, Rust 1.100.1, profil `release`, données
  temporaires locales ; CPU uniquement. Code mesuré : [main à 373](https://github.com/Gladius33/SimuMonde/commit/f1b3b4738cebf896dcce6158a71a093e7cc27760).
- Graine 351, 250 et 1 000 résidents. Chaque instanciation fait 60 ticks,
  sauvegarde, reprend 60 ticks et compare à 60 ticks de contrôle sans
  reprise. Le résultat doit contenir 8 ventes et les sauvegardes finales
  doivent être **identiques octet pour octet** ; aucune tolérance numérique
  n'est admise pour cette preuve. Douze répétitions par population après
  un lancement non comptabilisé.
- CPU : temps utilisateur + système du processus enfant, hors compilation.
  RAM : pic propre au processus Linux (`VmHWM`), incluant les deux instances
  nécessaires à la comparaison, et non la RAM du seul monde.
- Budget de non-régression de cette configuration : P95 CPU ≤ 250 ms et
  pic RAM ≤ 64 Mio par processus. Ce ne sont ni des seuils cliniques, ni
  des objectifs universels pour d'autres machines ou tailles. Avec douze
  échantillons, le P95 par rang est le maximum observé.

```sh
cargo +1.100.1 build --locked --release -p simumonde-agents \
  --features legacy-full --example regional-household-smoke
python3 scripts/measure-foundation-central.py \
  target/release/examples/regional-household-smoke
```

## Mesure du 3 décembre 2026

| Résidents | CPU médian / P95 | Temps réel médian / P95 | Pic RAM max | Réouverture médiane / P95 | Checkpoint |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 250 | 17,264 / 21,320 ms | 17,569 / 21,611 ms | 7 684 Kio | 1,371 / 1,556 ms | 26 908 octets |
| 1 000 | 44,004 / 49,420 ms | 44,286 / 49,712 ms | 8 112 Kio | 1,667 / 2,028 ms | 106 033 octets |

Les 24 exécutions ont passé les invariants et les budgets. Empreintes
déterministes du checkpoint final : `3251be79efa200e9` (250) et
`485abff6d086cbc2` (1 000), pour identifier ce test, non pour authentifier
des fichiers. Exécuter de nouveau le protocole pour qualifier une autre
plateforme ou un changement du moteur.

Une seconde série, exécutée via le script public, a également passé les
budgets. Sur cette série le P95 CPU à 1 000 résidents est de 70,387 ms
(pic RAM 8 112 Kio), contre 49,420 ms à la première. Les empreintes et le
nombre de ventes sont inchangés : les temps ne sont pas des constantes.
