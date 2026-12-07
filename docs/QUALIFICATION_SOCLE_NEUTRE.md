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

### Renouvellement sur la révision fusionnée 493

La [CI de la PR 210](https://github.com/Gladius33/SimuMonde/actions/runs/47175646097)
a exécuté les parcours du tableau ci-dessous. Le checkout vérifié par la CI
(`f1c3d7d1d55377d177996c8b3182b872f68f2775`) et le [commit fusionné](https://github.com/Gladius33/SimuMonde/commit/1ebefd5380e31ea4feb02280145853fc970bc88d)
ont le même arbre `8407e94d30b5fe6d80cc711bd195990aeb818e50`.

| Cible CI | Tests Rust du workspace | Installation neuve, exécution et refus d'écrasement | SDK extrait compilé hors ligne |
| --- | ---: | --- | --- |
| GNU/Linux x86_64 | 566 | Réussis | Réussi |
| Windows x86_64 MSVC | 565 | Réussis | Réussi |
| macOS arm64 | 565 | Réussis | Réussi |

Les parcours exécutés installent le vrai binaire dans un nouveau préfixe et
l'utilisent depuis le terminal. Ils vérifient également que le fichier de
simulation ne change pas lors d'un contrôle et que l'installation ne peut pas
remplacer un répertoire concurrent. Le consommateur externe est compilé avec
le SDK extrait seul, sans dépendance de domaine. Les preuves ci-dessus ne
concernent pas le navigateur.

La génération groupée hors ligne de la paire runtime/SDK et le test réel
d'arrêt forcé avant publication sont spécifiques à GNU/Linux dans cette
qualification. L'audit de désinstallation est un plan sans suppression,
non pris en charge sous Windows. Aucune signature, attestation indépendante,
preuve multi-écrivains ni garantie générale contre les coupures d'alimentation
n'est établie. Ces résultats ne qualifient ni les scénarios historiques ni
le produit médical.

## Vérification native renouvelée sur les preuves de 679

La [CI 47305969093](https://github.com/Gladius33/SimuMonde/actions/runs/47305969093)
a testé la révision `c4ab160b1b7541828df6b745147845704c90e984`,
de même arbre que le commit de registre
`c283e2eeaac07ead6b3bcde9e36800c986e36566`.
Le périmètre est le produit neutre sans interface, domaine métier ni
dépendance de compilation. Le chemin P01 composé est vérifié séparément.

| Preuve commune aux trois cibles déclarées | Résultat testé |
| --- | --- |
| Produit headless isolé | Compilation hors ligne dans une cible vide, seul `simumonde-core`, aucune feature ni dépendance ; quatre événements à quatre ticks. |
| Transaction | Deux intervalles produisent les mêmes octets que les commandes successives ; le dernier intervalle invalide annule la sortie et un fork n’écrase pas une cible existante. |
| SDK extrait | Source identique sur les trois systèmes, SHA-256 `6dbc77d9f25d700b3e3dd48935f0fceaf1cecbe6b6593cb214f254eb0cb80b1a`. Le consommateur n’ajoute qu’un arc vers le SDK et tourne après retrait des sources. |
| Reprise du consommateur | Quatre pas, 250 ms de dette ; même fichier `da522408ac77091bfc4f766273dbc6c75e94a7e713562241c4b2f1c6dad3d146`. Le renvoi du premier reçu ne réécrit pas le fichier. |
| Installation vérifiée | L’installation dans un préfixe neuf, le lancement du binaire installé et la non-écriture dans un préfixe existant passent sur les trois cibles. En revanche, les deux tests d’audit des liens et du plan de désinstallation nécessitant des descripteurs POSIX sont explicitement ignorés sous Windows. |
| Arrêt forcé **du socle neutre** | Le test nommé `killed_native_writer_leaves_only_previous_clock_extensions_and_receipt_authoritative` a réussi sur chacune des trois cibles. Il arrête le processus avant publication, conserve l’ancien fichier et exprime la reprise dans un second processus. |

Linux GNU x86-64, Windows MSVC x86-64 et macOS ARM64 ont tous produit
et utilisé leur archive native. Dans ce contrôle, « reproductible »
pour ces archives signifie « mêmes octets d’archive à partir du même
exécutable », pas reconstruction indépendante identique sur les trois
systèmes ni identité des exécutables entre plateformes. La différence
du **nombre** de tests Linux vient du test distinct du fork de l’ancien
module apparié, pas du test d’arrêt du socle neutre.

Sur le commit fonctionnel fusionné `d2ef624ce532e5283fb40fca09a205fc620ed5c2`,
une préqualification Linux séparée a reconstruit bit pour bit la paire
runtime/SDK, puis installé le véritable paquet frais sans chaîne de
compilation. Le test installé a rejoué un reçu sans écriture au tick 2,
avec 25 ms de dette. La preuve Linux ne s’attribue pas au checkout CI et
ne prouve pas une reconstruction complète Windows/macOS. Pas de garantie
multi-écrivains, de durabilité après coupure d’alimentation ni de déploiement
dans un répertoire modifiable en concurrence. En particulier, la
qualification historique, les conditions de distribution et le critère
M07-04 ne sont pas déclarés clos par cette seule note.

### Audit en lecture seule du préfixe installé

Sous Windows, le parcours `verify-prefix` ou `plan-removal` est limité à
un préfixe d’installation local sur un lecteur fixe. Il ouvre le volume,
puis inspecte chaque nom attendu depuis son descripteur de répertoire,
sans suivre les points de réanalyse. Il ne traverse pas les entrées
inconnues et ne prend pas les liens physiques partagés pour des fichiers
d’origine. Il compare le contenu à l’archive de confiance, ne prétend
pas vérifier les permissions POSIX avec le modèle Windows, et ne supprime
jamais rien. Le plan est une liste indicative, pas une commande à exécuter.

Cet audit n’est pas un instantané ni une garantie contre les modifications
faites en parallèle par un tiers ou un administrateur. Choisir un préfixe
privé sur un volume local, sans dossier partagé ni écrivain concurrent ;
une impossibilité d’inspection est un refus, non un résultat « intact ».
Sur POSIX, le parcours de descripteurs sans suivi des liens et la vérification
des permissions archivées restent inchangés.

## Qualification de l’artefact neutre sur les trois systèmes, itération 688

La [CI 47312549442](https://github.com/Gladius33/SimuMonde/actions/runs/47312549442)
a réellement testé `58de141e3d1bc66d705817fa75d82441b766253f`. Le [commit fusionné](https://github.com/Gladius33/SimuMonde/commit/fcb0bc9bdbddd816427059547a9e4ffedf421f28)
a exactement le même arbre `1d6f822c91cf4066d028736f129edbed3174545a`. Les preuves se rattachent aux
commits qui ont effectivement construit les archives.

| Cible | Empreinte de l’archive runtime | Constructions indépendantes à l’identique | Binaire installé |
| --- | --- | ---: | --- |
| GNU/Linux x86-64 | `92b43756d067da9d710e317ab9c2737bf0d8f7d95ec6dfd0eaf8456cda25cd77` | 2 | reprise et audit validés |
| Windows MSVC x86-64 | `66a3b0aec5e651fe999ead8c443f02f7f37bef3565d445a6f72646c38a5db62c` | 2 | reprise et audit validés |
| macOS ARM64 | `fa38bc2951be63d19aabb340ffd6b2235f65d7911065a820df966b673b9d84d2` | 2 | reprise et audit validés |

L’archive SDK source de cette révision est la même sur les trois cibles :
`32929a406586348c162447965257e7471cad93acfb068331b1589a315a82a298`. Le graphe du consommateur vérifié est
`external-signal-demo → simumonde-core` ; le socle n’a aucune dépendance
à un domaine, à l’économie ou à l’affichage. La reconstruction native
repart des sources épinglées et utilise un répertoire neuf à chaque fois.
Les archives d’une même cible coïncident bit à bit, pas les binaires
entre cibles. Le scénario réellement installé est rouvert au tick 2,
avec 25 ms de dette ; le renvoi du reçu n’écrit pas.

Sur les trois cibles, le test d’arrêt avant publication protège le point
précédemment engagé. L’audit d’installation vérifie les octets et refuse
les chemins attendus remplacés par des liens, les fichiers partagés et les inventaires hors borne ;
aucune suppression n’est exécutée. Sous Windows, les deux tests d’inventaire
et de liens exécutent maintenant le mode natif au lieu d’être ignorés :
le contrôle n’assimile pas les permissions Windows aux modes POSIX.

**Critère M07-04 qualifié pour le paquet neutre testé**, sur les trois
cibles nommées et sous les contraintes d’utilisation documentées :
répertoire de confiance, pas d’écrivains concurrents, pas de prétention
à la durabilité après panne. Aucune signature, attestation externe ni
distribution de paquet. Cette preuve ne clôt ni les cas de parité du
monde historique, ni les parcours navigateur historiques, ni la V1.

Développement : 683–684 (audit Windows), 686–687 (reconstruction native
et preuve de réception), avec 685 et 688 en vérifications seules.
Les [instructions du candidat neutre](native-core-portable-candidate.md)
permettent de répéter ce périmètre sur la cible disponible.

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
| M07 | M07-04 est qualifié pour le paquet neutre sur les trois cibles déclarées, avec les preuves et limites ci-dessus. Le registre exige encore ses preuves propres de parité 320 cas (M07-01), navigateur 24 parcours (M07-02) et mesure représentative (M07-03) ; le test neutre n'est aucune de ces preuves. |

Pour déclarer un écart historique accepté, documenter d'abord la ligne et
obtenir l'approbation explicite requise ; l'absence de navigateur ou de domaine
dans un artefact autonome n'est pas en elle-même une exemption.

## Écriture coopérative d’un scénario Rust

Pour sérialiser les écritures effectuées par plusieurs processus SimuMonde
dans le même dossier privé sur un système de fichiers local, utiliser
uniquement les deux commandes gardées après l’initialisation :

```sh
simumonde-scenario advance-guarded checkpoint.sm tentative-garde-001 50
simumonde-scenario advance-workload-guarded checkpoint.sm charge.tsv
```

Le verrou est non bloquant. `WriterBusy` ne publie rien et ne réclame
aucun reçu ; la même clé peut être réutilisée après libération. Le fichier
vide `.simumonde-writer-lock` est partagé par tous les checkpoints du
dossier et doit rester en place. Ne pas le supprimer, le déplacer ou
changer les permissions pendant l’exploitation. Le système libère le
verrou quand le dernier descripteur du détenteur est fermé.

Les commandes gardées exigent un checkpoint V2 ordinaire. Elles conservent
le même format de résultats et les mêmes règles de rejeu que les commandes
existantes. Un rejeu complet ne réécrit pas le checkpoint. Éviter les
alias répartis entre des dossiers distincts et ne pas mélanger commandes
gardées et non gardées (ni autre outil modifiant le checkpoint ou le
dossier). La comparaison du fichier source refuse un changement observé,
mais ne transforme pas le verrou en protection contre ces autres outils.
Ce contrat ne qualifie ni les répertoires partagés en réseau ni les
coupures de courant. Aucun module métier n’est chargé.

Le verrou utilise `File::try_lock` de la bibliothèque standard, disponible
depuis Rust 1.89. Le socle et le composant Agents, qui dépend du socle,
déclarent donc Rust 1.89. Le SDK du socle reprend ce minimum ; les autres
manifestes ne changent pas. La CI complète continue d’utiliser le
compilateur épinglé par le projet. Ce changement ne fixe pas à lui seul
une nouvelle version minimale d’OS.
