# Tester le socle neutre déjà installé

Après une [installation vérifiée](native-core-scenario-install.md), lancer
cette commande avec Python 3.12+ et une copie de confiance du script :

```sh
python3 scripts/smoke-installed-core.py ./scenario-local/bin/simumonde-scenario --sha256 <empreinte-du-binaire>
```

Utiliser le chemin du binaire signalé par l'installateur. L'empreinte
attendue est celle de **l'exécutable**, relevée dans `SHA256SUMS`
de l'archive préalablement vérifiée avec une empreinte de confiance,
pas celle du tar ni celle calculée après coup sur un binaire inconnu.
Sous Windows, utiliser le chemin en `.exe` et, si nécessaire, `py -3`.
Mettre le chemin entre guillemets s'il contient des espaces.

Le script ne télécharge, n'installe et ne compile rien. Il exécute
uniquement le binaire local épinglé, avec un planning et des sauvegardes
synthétiques dans un répertoire temporaire privé qu'il nettoie. Aucun
fichier de scénario existant n'est demandé ou modifié. Utiliser une
installation locale ordinaire sous votre contrôle, sans modification
concurrente, et un répertoire temporaire compatible avec les liens physiques.

En cas de succès, la commande affiche un petit JSON. L'original reste au
tick 4, registres `[8, 0, 0, 0]` ; après vérification, bifurcation exacte et
redémarrage, la branche atteint le tick 5, registres `[10, 0, 0, 0]`.
Le reçu déjà retenu est rejoué sans modifier la branche ; chacun termine
avec 0 ms de dette. Un écart ou une erreur donne un code de sortie non nul.

Ce contrôle confirme un parcours du binaire sur *cette* machine ; il
n'authentifie pas l'éditeur et ne valide ni une autre plateforme, ni
l'import historique, ni un domaine de simulation.
