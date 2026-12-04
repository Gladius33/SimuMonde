# Mesure reproductible des modèles passifs P01

Portée : deux charges fictives de régression, pas une mesure de la
physiologie humaine, de la V1 complète ou des performances chez un utilisateur.

Mesure du 4 décembre 2026 : exécutable optimisé Rust 1.100.1, GNU/Linux
x86_64, noyau 6.18.64, Intel Xeon Platinum 8573C, 9 processeurs logiques
accessibles au processus. SHA-256 de l’exécutable effectivement mesuré :
`42e6e26827b6bb9a4d20750c473311c37330a2441b7d63142900a1b8aa98fb73`.
Cinq processus indépendants par charge, un million d’exécutions de la
fixture à partir d’un état neuf dans chacun.

| Charge | Observations par processus | Temps interne médian et plage | CPU utilisateur médian | RSS maximal médian |
| --- | ---: | --- | ---: | ---: |
| Respiration passive isolée | 2 000 000 | 77,90 ms (74,43–85,15 ms) | 70 ms | 1 200 Kio |
| Scénario passif calculé assemblé | 3 000 000 | 393,90 ms (370,72–419,30 ms) | 390 ms | 1 200 Kio |

Le temps interne inclut le calcul et la création des observations en mémoire,
sans sérialiser une trace par répétition. GNU time mesure le processus entier,
démarrage compris, avec une résolution CPU de 10 ms ; le temps système
médian rapporté est 0 ms à cette résolution. La RSS est le maximum du
processus, pas l’allocation marginale du modèle. La machine est mutualisée.
Aucun serveur, navigateur, GPU, module économique ou donnée externe n’est
lancé dans ces parcours.

```sh
cargo +1.100.1 build --locked --offline --release -p simumonde-medical --no-default-features
for profile in passive-respiration calculated-scenario; do
  python3 scripts/benchmark-native-medical.py \
    --binary target/release/simumonde-medical --workload "$profile" \
    --repetitions 1000000 --samples 5
done
```

Le script exige GNU time sous Linux. Si nécessaire, indiquer son chemin avec
`--time-binary`. La sortie JSON vérifie le nombre de répétitions et
d’observations et rapporte les mesures individuelles et l’identité du binaire.
