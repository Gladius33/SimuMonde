# P01 : comparer deux contrôles fictifs dans deux profils d’entrée

Le contrat ci-dessous réutilise le même moteur natif explicitement choisi,
Pulse 4.4.0 **ou** BioGears 8.2.0, pour les quatre couples profil/contrôle.
L'API Rust contrôle deux fois le témoin indépendant de chaque profil :
aucun résultat n'est émis si les deux témoins diffèrent, même tardivement.
Chaque écart est calculé par rapport au témoin du même profil, jamais à un
autre modèle ou profil. Il n'y a pas de moyenne entre personnes, de dose,
de diagnostic, de conseil d'effort ni d'inférence de traitement.

Exemple de document (champs séparés par des tabulations) :

```text
simumonde-fictional-study-router-v1
engine	pulse-4.4.0

simumonde-fictional-exercise-panel-v1
engine	pulse-4.4.0
subject	plum	male	37	1.81	78
subject	lavender	female	48	1.68	65
window-ms	1000	5000
level	0.09
level	0.25
sample-ms	0
sample-ms	1000
sample-ms	4000
sample-ms	5000
sample-ms	10000
```

`local-study-check-stdin < panel.tsv` valide les quatre entrées sans
démarrer d'exécutable. Pour lancer, utiliser
`local-study-run-stdin NATIVE_PROBE OPERATOR_ROOT < panel.tsv` avec deux
chemins absolus de l'opérateur. Pour BioGears, indiquer
`biogears-8.2.0` aux deux lignes `engine` et fournir son propre pilote et
répertoire de travail. Un autre moteur n'est jamais essayé en repli.
La numérotation des lignes `sample` suit l'ordre d'entrée ; les
observations aux limites précèdent l'application ou le retrait du
contrôle. Les trois grandeurs sont les observations des moteurs, pas une
validation par des mesures externes. Aucun moteur ou actif tiers inclus.

Pour un kit destinataire installé localement, la même requête peut être
lancée en ajoutant `--panel-two-workers` au mode `--execute` de
`scripts/run-local-study-kit.py`. Ce mode facultatif accepte uniquement
un panneau fictif Pulse. Le kit vérifie le contrat avant de lire les actifs,
crée deux copies privées contrôlées avec le même SHA-256 du manifeste,
puis vérifie à nouveau les deux copies avant d'émettre un reçu. Le format
de résultat et du reçu reste identique au mode série ; le reçu ne mesure
pas les performances et n'atteste aucune capacité clinique.

Pour reproduire un reçu de ce kit, `reproduce-local-study-receipt.py fresh`
vérifie d'abord les empreintes exactes du kit, de la requête et du reçu
d'origine. `--panel-replay workers` choisit une nouvelle exécution à deux
processus. `--panel-replay cross-check` effectue deux exécutions séparées
sur ce même kit, une série et une parallèle : la comparaison globale
n'est vraie que si la série correspond au reçu et au résultat parallèle.
Le mode `check` reste sans exécution. Aucun mode ne restaure un état ni
ne certifie l'origine du reçu ou la validité clinique du modèle.

Pour mesurer le débit sur une machine disposant de ressources suffisantes,
le CLI local offre aussi `local-study-panel-four-workers-stdin NATIVE_PROBE
A_LOW A_HIGH B_LOW B_HIGH`. Les quatre dossiers fournis par l'opérateur
doivent être distincts, non imbriqués et porter le même manifeste. Chaque
processus traite un couple profil/contrôle ; l'ordre de sortie reste
celui de la requête. Toute erreur d'une branche ou divergence du témoin
d'un profil annule le résultat. Cette option ne modifie ni le défaut
séquentiel, ni HTTP, ni le kit destinataire. C'est une expérience de
débit pour des scénarios fictifs, sans mesure ou conclusion clinique.

Le même mode est disponible dans le kit via `--panel-four-workers` avec
`--execute`. Il est incompatible avec `--panel-two-workers`. Les quatre
copies privées sont contrôlées avant et après le calcul ; le reçu ne
change pas de format. Pour reproduire un reçu existant, choisir
`--panel-replay four-workers` ou `--panel-replay cross-check-four`.
Le second choix compare aussi à une exécution séquentielle neuve.

## Envoyer les deux profils en JSON

Le kit extrait accepte aussi un document ASCII versionné :

```json
{
  "schema": "simumonde-fictional-exercise-panel-json-v1",
  "engine": "pulse-4.4.0",
  "subjects": [
    {"label":"juniper","sex_model":"male","age_years":"37","height_m":"1.81","mass_kg":"77"},
    {"label":"sage","sex_model":"female","age_years":"48","height_m":"1.68","mass_kg":"64"}
  ],
  "window_ms": [1000, 5000],
  "control_levels": ["0.1", "0.23"],
  "sample_ms": [0, 1000, 3000, 5000, 10000]
}
```

Utiliser des profils et labels fictifs uniquement. Le client
`scripts/local-experiment-json.py compile panel.json` produit le même TSV.
`check` prend le kit et les empreintes exactes, mais aucun actif ni choix
de parallélisme. `run` exige aussi les entrées natives explicitement choisies.
`--panel-workers 2` ou `--panel-workers 4` est facultatif, réservé à
`run` avec Pulse. L’ordre des sujets est conservé ; l’ordre des clés JSON
ne change pas le TSV. Les unités, limites et refus restent ceux du
routeur installé. Ce chemin n'ajoute ni mécanisme de maladie, ni traitement
ou validation clinique.

### Vérifier ou refaire un reçu JSON

Pour conserver la chaîne depuis le document d'origine, passer
`--input-format json` à `reproduce-local-study-receipt.py`, avec
`--request panel.json` et le reçu JSON complet de `run` (non réenregistré,
non modifié). L'empreinte `--receipt-sha256` est celle du reçu complet,
pas celle du reçu interne. L'outil vérifie séparément les octets du document,
la requête compilée et le reçu natif avant de vérifier le kit.
`check` ne démarre pas le fournisseur ; `fresh` redémarre le scénario
avec les entrées natives explicitement épinglées. Ni l'un ni l'autre
ne restaure un état ou n'authentifie l'auteur du reçu.

### Lire les mesures en JSON sans relancer le moteur

Le kit extrait contient `scripts/read-local-panel-views.py`. Donner le
document fictif d’origine et le reçu complet de `run` :

```sh
python3 scripts/read-local-panel-views.py panel.json --document-sha256 EMPREINTE_DOCUMENT \
  --receipt receipt.json --receipt-sha256 EMPREINTE_RECU
```

La sortie est un seul JSON. Il restitue, dans l’ordre d’origine, les
échantillons de chaque profil fictif, les unités et les écarts par rapport
au témoin du même profil. Les mesures conservent leurs chaînes décimales ;
les écarts sont vérifiés en flottants binaires comme dans le moteur.
Une grille, un identifiant, une unité ou un écart inattendu est refusé
sans produire de sortie. L’outil n’exécute aucun moteur, ne vérifie pas
l’identité du producteur du reçu et ne valide ni traitement ni résultat clinique.

### Lecture hors ligne d'une trajectoire de timing fictive (v2)

La même commande accepte un document
`simumonde-fictional-copd-timing-panel-trajectory-json-v2` et le reçu JSON
complet de son exécution. Elle vérifie les deux empreintes et revalide les
observations et les écarts avant d'écrire le résultat. Les valeurs natives
restent des chaînes décimales ; le résultat conserve le preset, le calendrier
et le temps de chaque observation. Le résumé v1 sans observations est refusé.

Aucun modèle n'est relancé. Cette lecture n'authentifie pas l'exécution
d'origine et ne valide ni une trajectoire clinique ni un traitement.

Pour exécuter la trajectoire fictive v2, `local-experiment-json.py run`
accepte aussi `--panel-workers 3`. Cette option vérifie d'abord que le
moteur installé annonce précisément le contrat de timing v2 sans
exécuter le modèle. Elle prépare trois copies privées du même manifeste
de données et les vérifie à nouveau après l'exécution. Elle n'est pas
acceptée pour le résumé v1 ou le panneau d'exercice. Sans l'option,
l'exécution reste séquentielle. La lecture hors ligne n'utilise aucun
de ces modes et ne lance pas Pulse.
