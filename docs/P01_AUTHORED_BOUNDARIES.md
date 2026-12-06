# P01 : programme de sollicitations synthétiques

Le binaire autonome accepte des paliers inventés et mesurés dans les unités du
modèle. Il ne lit aucun dossier patient, ne propose aucune intervention
clinique et ne nécessite ni serveur, ni navigateur, ni module économique.

Créer un fichier TSV ASCII tel que celui-ci. Les séparateurs sont des
tabulations et les décimales utilisent le point.

```tsv
p01-boundary-program-v1
duration_ms	airway_cmh2o	inflow_ml_per_s
1000	0	5.545177444479562
1000	-0.5	5.545177444479562
1000	0.5	5.545177444479562
```

```sh
simumonde-medical authored-run < program.tsv
```

Chaque ligne maintient les deux entrées du modèle pendant sa durée (de 1 à
60 000 ms). Le programme accepte 1 à 128 paliers, au plus 600 000 ms au total
et 32 Kio de texte. Un fichier invalide ou un calcul invalide est rejeté sans
publier de trace partielle. Pour la même entrée, le même binaire redonne la
même trace. La composition tient les volumes de fin de pas pendant l’échange.
Les sorties ne sont ni des constantes vitales mesurées, ni une simulation
d’un traitement.

## Reprendre un programme

```sh
simumonde-medical authored-save 1 state.bin < program.tsv
simumonde-medical authored-resume state.bin < program.tsv
```

La première commande publie le checkpoint après le premier palier et émet
le préfixe. Seule une coupure intermédiaire est acceptée. La seconde commande
exige les octets exacts du même programme, vérifie l’état enregistré en
rejouant le préfixe, puis poursuit depuis l’état effectivement chargé.
Elle n’émet que le suffixe et n’écrit pas dans le checkpoint. Chaque sortie a
son propre en-tête TSV.

Le fichier de destination doit être neuf et placé sur un système de fichiers
prenant en charge les liens physiques. Ne pas traiter le checkpoint comme un
format authentifié ou une promesse de durabilité après coupure de courant.
Aucune reprise entre binaires ou plateformes différents n’est garantie.

## Vue échantillonnée

```sh
simumonde-medical authored-observe 500 air-alveolar-pressure < program.tsv
```

La commande ne montre que la dernière observation terminée avant chaque
instant d’échantillonnage, avec son propre horodatage. Elle n’interpole pas
de données ni n’anticipe le prochain pas. Avant le premier pas terminé, elle
indique `no-source`. Une capacité explicitement absente (par exemple
`oxygen-saturation`) reste `unavailable`, sans valeur, même si le moteur
possède des stocks fictifs. L’horodatage et les valeurs ne sont pas des
lectures cliniques. Une cadence demandant plus de 128 lignes est refusée.

## Comparer un changement d’entrée

```sh
simumonde-medical authored-adjust 1000 0 5.545177444479562 < program.tsv
```

Cette commande compare deux exécutions du même programme synthétique. Un
palier est sélectionné par son **instant de début** en millisecondes ; la
pression de voie et l’entrée hydraulique de ce seul palier sont remplacées
dans la seconde branche. Les durées et les autres commandes ne changent
pas. Un milieu de palier ou la fin du dernier palier est refusé.

Le rapport indique la frontière choisie et la première ligne où les
sorties du modèle divergent, ou `none` s’il n’y en a pas. Les observations
précédentes et le bilan de quantité sont contrôlés, pas seulement la
différence entre les commandes. Ce résultat n’est pas une intervention
clinique ni une recommandation appliquée à une personne.

## Déclenchement causal, exemple mathématique

```sh
simumonde-medical authored-trigger 0.1 < program.tsv
```

La commande repère le premier instant où la valeur absolue de la pression
calculée atteint le seuil indiqué **après** validation du pas. Si un autre
palier existe, la branche comparée emploie alors une pression d’entrée
nulle pour ce seul palier suivant, avec la même entrée hydraulique. Un
franchissement au dernier instant ne déclenche rien. Le rapport sépare l’instant
observé, la ligne modifiée et la première différence véritable de sortie.
Le seuil, la règle et le résultat sont synthétiques, sans interprétation
médicale ni prescription.

### Reprendre la branche déclenchée

```sh
simumonde-medical authored-trigger-run 0.1 < program.tsv
simumonde-medical authored-trigger-save 0.1 1 state.bin < program.tsv
simumonde-medical authored-trigger-resume 0.1 state.bin < program.tsv
```

La commande sans sauvegarde émet la trajectoire effectivement modifiée.
Le checkpoint lie les octets du programme, la valeur binaire du seuil et
l’état exact après la coupure. La reprise reconstruit le plan pour le
vérifier, puis avance l’état chargé, sans appliquer deux fois la commande
de remplacement. Elle est en lecture seule et refuse les entrées modifiées.
La sauvegarde refuse un fichier existant ; aucune authentification ni
reprise entre différentes versions du moteur n’est promise.

## Isolated held-air-wall work ledger

Run `simumonde-medical wall-energy-run < program.tsv` independently of
any native provider, renderer or liquid solver. For example (tab
separators):

```tsv
p01-wall-energy-program-v1
wall	1	1	1	1	2	0	0	0	0
duration_ms	airway_cmh2o	muscle_cmh2o
1000	3	0
1000	0	0
```

The `wall` row contains two resistances (cmH2O·s/L), two regional
compliances and shared wall compliance (L/cmH2O), two signed initial
excursions (L), and fixed actual and reference material occupancy (mL).
The pressure signs use the same common gauge as the wall solver. Limits
on input size, phase count and duration are the standard authored limits.
A malformed or numerically unresolved phase produces no result, not a
partial ledger.

For backward Euler and fixed additive occupancy, the held pressure
difference times summed volume displacement equals elastic storage
change plus two nonnegative terms: resistance loss and the implicit
scheme's own discrete loss. The ledger reports both explicitly. Storage is
a quadratic in the two signed air excursions and the shared occupied
volume. Each region's end-step equation and the aggregate work balance
are checked separately. An unsuccessful roundoff check refuses the
audit without committing a step. Reconfiguration, changes of occupancy,
liquid energy, and energy balance of coupled compartments are outside
scope. These values in cmH2O·L describe the mathematical fixture only;
they have no patient setting or clinical interpretation.

### Work mismatch at the sampled passive wall-liquid interface

`simumonde-medical reciprocal-passive-work-fixture` is a fixed three-phase
example. The passive liquid pressure drop decays exponentially with held
external gauges, so its resistance loss is the independent time integral
of conductance times pressure drop squared. The air wall uses the
discrete ledger above. The two budgets convert to joules before summing.

Updating the held occupancy changes the wall's stored energy while holding
the final air volumes fixed. The output shows that boundary reset and the
elastic work done on liquid by the start-held A gauge separately. Prescribed
muscle work on the liquid is exterior, not part of the mismatch. The signed
sum of the reset and elastic contribution
is the interface mismatch: even with locally balanced models it need not
be zero. The accounting residual *after including that mismatch* is not a
claim of energy conservation for a continuous model. No driven return,
active pump or patient model is represented by this audit.

### Optional simultaneous passive mathematical reference

`simumonde-medical joint-passive-reference-fixture` compares the same
synthetic initial stocks and three held phases with the ordinary sampled
reference. It does not replace the ordinary solver. The optional update
solves three simultaneous increments on a common pressure / volume basis:
two air excursions and liquid chamber A in litres, with chamber B derived
from the unchanged total. One quadratic wall potential depends on all
three coordinates. The liquid driving term includes exterior B and the
prescribed muscle gauge; no active return is available.

The joint backward-Euler work equation separately reports its physical
resistance loss, numerical implicit dissipation and uncorrected residual.
The sampled interface mismatch is printed only as a comparison term of
the **other** trajectory, never as compensation for the joint reference.
Out-of-storage held equilibrium or unresolved arithmetic refuses the
whole step. The example verifies a restricted discrete model; it does not
establish clinical usefulness, superiority for an actual organism,
continuous energy conservation, or equivalence of the two trajectories.

Use `joint-passive-work-run < program.tsv` for an authored joint-reference
timeline with the demonstrated mechanical initial setup. The accepted
source is the original five-column reciprocal TSV documented above, with
**zero imposed return in every row**. A Rust caller can supply a different
validated zero-time initial setup. Unsupported or failing phases return
no partial output, whether requested directly or after a restart.

`joint-passive-work-save N NEW_PATH < program.tsv` writes one bounded new
checkpoint for an interior prefix. `joint-passive-work-resume FILE <
program.tsv` returns the suffix only, using the same mode, exact source
bytes and expected initial boundary. The reader independently replays the
prefix, comparing the recorded state byte for byte; it never uses an
unverified saved state or a different solver policy. Semantically similar
but lexically different inputs are rejected. The file write needs
same-directory hard links, does not overwrite a file and is neither an
authentication mechanism nor a power-loss durability guarantee. No
clinical or pump modeling claim follows from successful replay.

`simumonde-medical joint-passive-work-compare CHECKPOINT ALTERNATE.tsv <
BASELINE.tsv` reads a regular bounded alternate schedule and revalidates
the baseline checkpoint. It runs both complete suffixes from the same
verified mechanical state. Inputs before the fork must denote exactly the
same held commands; the baseline additionally must match the checkpoint's
raw bytes. The two suffixes must have the same measured time grid.
Changes after the fork compare liquid A volume, external work, and
physical loss as **alternate minus baseline**. There is no interpolation,
ranking, or interpretation of the sign. A failure on either side emits
no result, and neither input file is written. This is a mechanical
experiment, not a medical comparison.

### Supply a mechanical starting configuration

The four authored joint commands accept a trailing `--setup SETUP.tsv`
option. This optional, bounded file supplies a **mechanical model** at
time zero, not a medical profile. The exact version and unit labels follow
this three-line grammar (tabs):

```tsv
simumonde-joint-setup-v1
wall-cmH2O-L	1	1.5	2	3	2	-0	0.25
liquid-Pa-mL	600	400	3	4	0.5	650
```

The wall row has two resistances (cmH2O·s/L), two regional and one shared
compliance (L/cmH2O), then two signed air excursions (L). The liquid row has
two stored volumes (mL), two compliances (mL/Pa), one passive conductance
(mL/(s·Pa)), and a fixed reference occupancy (mL). No return path or
patient parameters are accepted. Use the same validated initial state on
save, resume and comparison; the checkpoint binds the initial model
bits, not the setup file's spelling. The separate authored timeline still
binds its exact original bytes. Omitting `--setup` explicitly chooses the
built-in demonstration. An unreadable, malformed or conflicting supplied
setup never falls back to it.
