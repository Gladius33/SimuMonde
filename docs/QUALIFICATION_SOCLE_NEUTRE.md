# Qualification technique du socle Rust neutre

**Verdict borné : candidat local Linux qualifié sur les parcours ci-dessous.**
Ce document ne vaut ni annonce de V1, ni validation des jalons historiques,
ni changement de périmètre. Il concerne deux artefacts distincts : l'exécutable
`simumonde-scenario` et le SDK source `simumonde-core`. Il ne qualifie aucun
domaine, serveur, navigateur ou convertisseur historique.

## Preuves exécutées

Révision contrôlée localement : `a0991d109440d85e2f25bb84d4ab002bd6812156`,
GNU/Linux x86_64, Rust et Cargo 1.100.1, le 3 décembre 2026.
La [révision publiée de comparaison](https://github.com/Gladius33/SimuMonde/commit/697971a62cb912ca99b97a751965bc0cbe619843)
a exactement le même arbre `2b6694b989a480e166a3553336c605ebc6f9f15c` ;
les empreintes locales ci-dessous enregistrent la révision effectivement testée.
« Réussi » ci-dessous signifie **exécuté sur cette révision et ce système**,
pas simplement présent dans le code ou le workflow.

| Contrôle | Résultat observé |
| --- | --- |
| Graphe du produit | Réussi : cible Cargo neuve, compilation verrouillée hors ligne sans fonctionnalités par défaut. Graphe résolu : seul `simumonde-core`, sans dépendance ni fonctionnalité activée. Seul exécutable compilé dans ce parcours : `simumonde-scenario`. |
| Exécutable extrait | Réussi : exécution native jusqu'au tick 4 avec quatre événements causaux ; avancement de deux intervalles identique octet pour octet au mode séquentiel ; échec du second intervalle sans publication ; bifurcation à destination neuve et lecture de vérification non mutante. |
| SDK et consommateur externe | Réussi : export canonique de la révision, extraction vérifiée puis compilation hors ligne ; seul arc Cargo normal `external-signal-demo → simumonde-core`, aucun autre paquet ni fonctionnalité activée. Les deux espaces sources, l'archive et les cibles de compilation ont été supprimés avant l'exécution des binaires copiés. |
| Reprise de l'extension externe | Réussi : un reçu perdu est rejoué sans modifier la sauvegarde ; pause de 777 ms sans changement des composants ni consommation des 450 ms en attente. Après reprise : 4 pas, 250 ms de dette. Les exécutions continue et redémarrée ainsi que les deux provenances SDK produisent le même fichier d'état (`da522408ac77091bfc4f766273dbc6c75e94a7e713562241c4b2f1c6dad3d146`). |
| Interruption réelle | Réussi : le processus écrivain est tué à la frontière instrumentée avant publication ; l'ancien état horloge/extensions et ses reçus restent seuls autoritaires. Une reprise dans un autre processus produit les mêmes octets que le scénario témoin. Ce test n'est pas une coupure d'alimentation. |
| Provenance de la paire runtime/SDK | Réussi : la présélection vérifie révision, cible, empreintes et manifestes, reconstruit localement le runtime à l'identique et reconstruit le SDK avec son exemple. Empreintes du runtime `00cb97707a759aaddf9299d78043f5908df0efeee29b05cee5e9e94864757739`, de sa provenance `0d7dd3976280045f561283e8e1f3454dfd9b21005626a6a4d0cc2cef9c5d23fa`, du SDK `408e050d060d5eff925b3db0c566a358a34d984883fdec66f09e1ea412bcf5b7`. Les empreintes de ce test ont été prises au moment de la production locale, pas fournies par une autorité externe. |

### Rejouer

Depuis un checkout de confiance sur la révision voulue, avec Python 3.12+,
Git et Rust 1.100.1 déjà disponibles :

```sh
export RUSTUP_TOOLCHAIN=1.100.1 CARGO_NET_OFFLINE=true
python3 scripts/verify-native-core-scenario-bundle.py --build
python3 scripts/verify-external-core-consumer.py
cargo test --locked --offline --no-default-features -p simumonde-core --test clocked_extension
cargo test --locked --offline --no-default-features -p simumonde-core --lib \
  killed_native_writer_leaves_only_previous_clock_extensions_and_receipt_authoritative
```

La [procédure candidate](native-core-delivery-candidate.md) contient les
commandes exactes de génération et de contrôle de la paire, avec les trois
empreintes à conserver indépendamment des fichiers reçus. Voir aussi
le [contrat des extensions](NATIVE_EXTENSION_CHECKPOINT.md).

### Plateformes et questions ouvertes

- Le [workflow natif](../.github/workflows/rust.yml) programme le test du
  paquet extrait et du consommateur sur Linux, Windows et macOS. Les
  exécutions [PR 206](https://github.com/Gladius33/SimuMonde/actions/runs/47171798605)
  et [PR 207](https://github.com/Gladius33/SimuMonde/actions/runs/47171821590)
  n'étaient pas terminées au relevé ; consulter le résultat de **l'étape**
  « Verify the isolated offline core scenario on the native runner »
  pour les trois jobs du SHA retenu, pas celui d'une ancienne révision.
- Le contrôle de provenance de la paire et le parcours d'installation ne
  constituent pas une qualification d'installation Windows/macOS. Il reste à
  établir, sur le commit livré, l'installation réelle, le contrôle installé,
  la désinstallation et la conservation des données pour les cibles annoncées.
- La reproductibilité d'un tar issu du même exécutable ne signifie ni
  binaires identiques entre OS, ni construction hermétique. Aucune signature,
  attestation indépendante, preuve multi-écrivains ou garantie générale de
  résistance à une panne d'alimentation n'est déduite de ce contrôle.

## Correspondance avec le registre M01–M07

Source : [critères et états du registre](SUIVI_ITERATIONS.tsv),
[règles de comptage](SUIVI_ITERATIONS.md) et [feuille de route](../ROADMAP.md).
Cette table classe les preuves ; elle ne change aucun état ni dénominateur.

| Chantier | Lien avec le produit neutre ; ce qu'il ne clôt pas |
| --- | --- |
| M01 | Provenance reproductible du **nouvel** SDK ; aucun nouvel examen des anciennes archives ou des 320 cas (M01-01/02), ni validation des interfaces et scénarios JSON v3 historiques (M01-03/04). |
| M02 | Horloge et dette, une cible isolée et trace causale donnent des preuves directes pour M02-02/03/04 sur cette tranche. Elles ne remplacent ni les comparaisons RNG/LOD de M02-01 ni l'isolation des autres composants annoncés. |
| M03 | Trajets, admission, positions et logistique historiques (M03-01 à 04) ne sont pas exécutés par le consommateur neutre. |
| M04 | Paie, fournitures, fiscalité, Centre/Est et autres états historiques (M04-01 à 04) sont hors du paquet testé ; aucune équivalence supposée. |
| M05 | L'affectation, les besoins abstraits historiques, les relations et les services de population (M05-01 à 04) ne sont pas prouvés par les deux callbacks neutres. |
| M06 | Preuves techniques de persistance atomique et paquet extrait (M06-01/03), et preuve bornée d'interruption pour une partie de M06-04. M06-02 exige l'autorité sur les états historiques dans le périmètre ; M06-04 comprend aussi le contrat de rendu. Aucun n'est clos par la seule preuve neutre. |
| M07 | Le contrôle Linux contribue à M07-04, mais ne conclut pas la sécurité, l'installation ni les trois OS de tout le socle. Le registre exige encore ses preuves propres de parité 320 cas (M07-01), navigateur 24 parcours (M07-02) et mesure représentative (M07-03) ; le test neutre n'est aucune de ces preuves. |

Pour déclarer un écart historique accepté, documenter d'abord la ligne et
obtenir l'approbation explicite requise ; l'absence de navigateur ou de domaine
dans un artefact autonome n'est pas en elle-même une exemption.
