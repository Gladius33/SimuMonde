# Démonstration native Centre / Est

Depuis la racine du dépôt, sur un répertoire privé et local :

```sh
cargo run --locked -p simumonde-agents --no-default-features \
  --features economy,navigation,behavior,social --bin simumonde-paired-market -- \
  demo ./paired-markets.state
```

Le fichier doit être **nouveau**. La commande ne remplace jamais un fichier déjà
présent. Elle joue un scénario borné à quatre résidents synthétiques sur les
bâtiments historiques du Centre et de l'Est, dans cet ordre :

1. Mettre les résidents en file, fermer le Centre et isoler la voie de fret.
   L'Est encaisse une vente : le transfert de file conserve l'ancienneté.
2. Fermer puis rouvrir le fichier économique, retrouver cette vente et cette
   file, rouvrir le Centre et la route, et servir les deux marchés.
3. Atteindre la frontière économique suivante. La paie verse effectivement 2 et
   3 selon les débiteurs d'origine ; l'Est achète 3 unités à la ferme avec le
   reste de sa caisse. Le total de monnaie des deux marchés, de la ferme et des
   quatre portefeuilles reste 80.

La sortie TSV donne les agrégats lus dans le moteur, pas des valeurs estimées :
caisses et stocks, état de la route, total des portefeuilles, demandes et dettes.
L'option `--uninterrupted` change uniquement la présence de la réouverture au
milieu du parcours. Le fichier final est identique octet pour octet.

Pour vérifier le résultat ensuite, sans écrire :

```sh
cargo run --locked -p simumonde-agents --no-default-features \
  --features economy,navigation,behavior,social --bin simumonde-paired-market -- \
  inspect ./paired-markets.state
```

La commande est hors ligne. Les arrivées synthétiques sont placées selon le
catalogue de navigation réel ; le moteur ne simule pas leurs décisions de
trajet dans cette démo. Le fichier reprend **l'économie et la file de service**,
pas le monde ni les itinéraires. La reprise démontrée est
celle d'un fichier natif avec un seul rédacteur ; elle n'est pas une garantie
après coupure de courant. Cette démo n'utilise ni aide publique simulée
ni argent réel.

## Parcours avec déplacements réels

La variante `travel` utilise le même exécutable et exige aussi un fichier neuf :

```sh
cargo run --locked -p simumonde-agents --no-default-features \
  --features economy,navigation,behavior,social --bin simumonde-paired-market -- \
  travel ./paired-travel.state
```

Deux résidents partent de points synthétiques au nord et suivent les itinéraires
calculés par le graphe réel vers le Centre et l'Est. Une coupure impose le détour
à l'Est ; une seconde isole les départs et bloque le fret. La récolte reste à
la ferme. Après reprise du fichier économique, seul le lien d'isolement
est rouvert : le détour reste en place et le fret livre deux unités à chaque
marché. Chacun facture ensuite une vente uniquement lorsqu'un trajet natif
a atteint sa destination. Les marchés, la ferme et les portefeuilles conservent
ensemble 52 unités monétaires simulées. Les nœuds du trajet et les coordonnées
des deux arrivées synthétiques figurent dans les diagnostics sur stderr.

Le point de reprise porte sur **l'économie seulement** : la navigation reste
en mémoire pendant la réouverture du fichier, sans téléportation ni reprise
de position depuis ce fichier. Deux périodes de fret sont jouées ; les
observations de vente proviennent de déplacements réels, mais le parcours
n'exécute pas toutes les autres activités du monde. Ici aussi,
`--uninterrupted` permet de reproduire le même fichier final sans réouvrir
l'économie, et `inspect` lit le résultat sans écrire.

## Reprise économique et navigation dans un seul fichier

La variante `travel-joint ./paired-travel-joint.state` joue le même parcours,
mais enregistre les trajets, les routes, les capacités et l'horloge de
navigation **dans le même fichier** que les deux marchés. À l'isolement, elle
recrée en mémoire le moteur de navigation depuis ce fichier, puis recommence
cette reprise pendant un trajet déjà engagé, sans recalculer la destination.
Les arrivées et les ventes se poursuivent ensuite. Un fichier neuf est exigé. Le résultat
natif doit être identique octet pour octet avec `--uninterrupted`.

Ce format optionnel est borné à 256 résidents dont l'intention est d'aller se
nourrir. Il ne contient pas une deuxième copie des portefeuilles, de la faim
ou des liens de ménage, et ne restaure ni les autres comportements ni le
monde complet. Les anciens formats de la démo continuent de fonctionner seuls.

## Continuer une scène jointe en cours

Créer d'abord un exemple arrêté en plein trajet :

```sh
simumonde-paired-market travel-joint ./pause.state --pause-in-transit
simumonde-paired-market joint-status ./pause.state
```

La sortie indique le tick et une révision hexadécimale. Recopier ces deux
valeurs pour ouvrir une continuation vers un **autre fichier neuf** :

```sh
simumonde-paired-market resume-joint ./pause.state ./suite.state TICK REVISION 100 --unpause
```

`--unpause` est exigé pour un fichier en pause et refusé si la scène tourne
déjà. La commande accepte de 1 à 256 pas natifs à vitesse fixe. Elle restaure
les trajets alimentaires existants, joue les ventes aux vraies arrivées et les
périodes de fret arrivées à échéance, puis publie un seul fichier complet. Le
fichier source n'est jamais modifié ; répéter la commande vers la même
destination ne rejoue ni ne remplace la vente. Un retard économique qui dépasse
la période prise en charge est refusé, pas rattrapé avec des entrées inventées.

La révision détecte une édition ordinaire entre l'inspection et la demande,
sans authentifier le fichier. Les octets de la source doivent rester
inchangés pendant le calcul. L'usage reste celui d'un rédacteur à la fois sur
un répertoire local. Une autre destination indique volontairement une branche
de simulation distincte, pas une deuxième autorité sur le même fichier.

## Variante Base, sans marché Est

```sh
simumonde-paired-market travel-base ./base-pause.state
simumonde-paired-market joint-status ./base-pause.state
simumonde-paired-market resume-joint ./base-pause.state ./base-suite.state TICK REVISION 75 --unpause
simumonde-paired-market inspect ./base-suite.state
```

Le parcours Base utilise le catalogue sans marché Est, avec un seul résident
synthétique et le Centre comme destination. Le trajet vers le Centre passe
de `10,1,6,7` à `10,1,2,7` quand le lien `1–6` est fermé ; le fret emprunte
alors le détour `10,1,2,7,6` sur le **même graphe**. Une deuxième coupure retient
deux unités de récolte à la ferme ; la reprise du fichier joint et la
réouverture du lien isolant permettent à quatre unités d'atteindre le Centre.
Ces quatre états du trajet et du fret ont été mesurés dans l'archive
v0.4.126, puis vérifiés via le binaire Rust réel.

Le résident poursuit le détour après la reprise gardée de la pause et paie
un seul achat à son arrivée ; 26 unités monétaires restent entre son
portefeuille, le Centre et la ferme. Les sorties **Base** n'affichent aucun
compte Est. Le slot fixe interne de l'Est reste fermé, vide, sans créance ni
salaire. Seuls les préfixes annoncés correspondent aux observations
historiques : la continuation joue les périodes du profil Rust, sans les
autres postes du cycle historique (par exemple ses frais externes), et
ne constitue ni la qualification de l'économie complète ni une sauvegarde
du monde entier. La source et tout fichier existant restent inchangés.

### Attaching an observed historical food queue (Rust API)

`PairedMarketFile::attach_historical_waiting` can initialize food service
from two outlet slices at one observed tick/time. The old v0.4.126 food key
`slot*2+1` identifies a resident, **not an outlet**. Resolve it to the
canonical stable resident ID and supply the correct Centre/Est slice. The
adapter checks the same live historical layout, roads, openings, Food
intention, arrival coordinates and route completion as native service.
Only residents who can pay from their already-authoritative paired wallet
are accepted. This is not a JSON importer and does not infer a missing
queue, recreate money, import assistance state, or simulate historical
destination changes. In particular, some old destination decisions
explicitly cleared a queue age; do not use an observation from before that
change as if it were the current frame.

Attachment is once-only, posts no purchase, and rejects past/future
frontiers inconsistent with the live frame, duplicate identities,
misidentified outlets or invalid ages without publishing. Existing paired
checkpoint encoding records the one age per resident; a fresh reopen will
use it when serving the next actual frame. The matched archived scope is
v3 save/reopen with two arrived, independently funded residents at each
outlet, then one service slot per outlet, oldest served first.

### Continue a joined food queue in the CLI

`simumonde-paired-market travel-fifo queue.smp` creates a fresh joined
checkpoint. Use the tick and revision from
`simumonde-paired-market joint-status queue.smp` with
`simumonde-paired-market resume-joint queue.smp first.smp TICK REV 1`.
Repeat with the frontier of `first.smp`, a fresh target and 80 steps to
complete the fifth resident's road trip. Neither command changes its source;
both refuse to overwrite a target.

Four parked residents mirror the archived Centre/Est queue observation.
The limit of one item in each outlet isolates age priority on the first
resumed frame; exactly one older resident buys per branch. A separate fifth
resident is dispatched on the native road graph before publication and
actually moves after the restart. This additional traveler and the
subsequent timed payroll are native integration checks, not a claim of
full archive equivalence. There is one cash/FIFO owner and no second
wallet in the navigation projection. The paired debtors pay their own
booked claims at the next due period without recharging any sale.

### After an interrupted local write

With the writer stopped, run
`simumonde-paired-market recovery-check COMMITTED_FILE STAGING_FILE` only
in a private, quiescent checkpoint directory. Supply both exact paths in
that directory. A `committed valid-paired` result includes normal typed
paired validation, unlike a `staging valid-envelope` result. A staging file
is never authoritative, even if completely written and synced. The
command does not list the directory, infer which destination the stage was
for, modify, delete or promote it. If the intended target is missing, use
the known committed source's `joint-status` and repeat the guarded
`resume-joint` command with the still-fresh target.

On GNU/Linux, a subprocess test terminates the real paired writer once
after it writes the header and once after file sync, before fresh-target
publication. The previous joined owner stays byte-identical; only an
explicit restart posts the two purchases, exactly once in the new fork.
The interruption evidence applies to local process termination at those
two boundaries. It does not qualify power loss, directory metadata
durability, concurrent writers, existing-target replacement, or other
filesystems.

### Bind two separately published checkpoints (Rust API)

A newly verified historical wait attachment can carry a bounded consistency
record of observed outlet membership, queued resident positions and goals.
No monetary or household columns are copied to the navigation projection.
Older unsealed files remain readable and usable with their normal economic
API, but cannot take this bind path: their old wait timestamps alone do not
prove the original branch. The record is not authentication. It is
captured when the live receiving geometry is checked, not inferred later
from a raw archive. The first subsequent retail frame consumes it.

Use `waiting_travel_frontier(nav_path, HistoricalLayout::EastMarket)`
on the opened paired economic source to check a **separately saved**
canonical native navigation file. Both outlet waits must match stable IDs,
exact observed tick/time and geometry, open outlets, valid arrival and
current own-wallet eligibility. The scope requires an active native Food
road route and rejects a different service destination or disconnected
remaining edges. Neither file may carry unrelated command receipts.
Pass the returned guard to
`fork_waiting_historical_travel(nav_path, layout, guard, fresh_target)`.
The call rechecks both sources and publishes one fresh joined checkpoint,
without modifying either input. Reopen that result normally or continue
with `joint-status` and `resume-joint`. This is a bounded Food-intent
composition, not arbitrary decisions, historical travel reconstruction,
or a concurrent compare-and-swap.

### Closed-East idle reassignment (Rust API)

When East is closed and Centre is open, `advance_idle_east_staff` can
reassign one wholly idle East worker at the same due 300-second
transaction used for paired wage and supply posting. Supply the complete
current East roster in stable resident order, borrowed from the real work
owner at that exact observation. The paired file stores the new
assignment and original debtors together; it does not store or settle a
second copy of work credits. For this bounded path an accrued second, a
remaining fraction under the East debtor, or a worker still at work
refuses the transaction. Active workplace closure, delayed catch-up,
liquidation and staffing inside the joined Food-travel projection need
other owners and are not represented here.

The matched archive case starts with two idle East workers and prior
unpaid claims. It moves only the first at 300 seconds, moves nobody on
the repeated boundary, and moves the remaining worker at 600 seconds.
New assignments change the employee provision; unpaid amounts remain
under the employers that originally incurred them.

### Close East with transferred native work (Rust API)

`PairedMarketFile::create_with_east_work` consumes a typed standalone East
`PayrollWorkCheckpoint` only if its payroll exactly equals the paired
payroll and its positive work credits belong to current East workers.
The caller must first quiesce and retire the original work controller and
exclude its backing file from future writes and runtime recovery. The
paired file stores one payroll, with the East work columns in an optional
record. This is not a two-file commit or the transfer of a live World.

`close_east_work` takes the expected current paired phase, converts owned
credits into claims under the original East debtor, preserves its
sub-unit remainder, and blocks East sales and freight in a single
publication. The normal policy shortcut cannot bypass it. A native
restart can continue paying the original East claims while the outlet
remains closed. This matches the bounded 400-second historical East
closure (existing debt 3, then 4, with no sale or freight) and also
preserves fractional credit in an independently tested native path.
Resident movement, active Work intent, other worksites, reopening with
new work, and automatic liquidation remain outside this profile.

For an **already transferred** paired file, the operator sequence is:

1. `simumonde-paired-market east-work-status FILE` checks the typed owner
   and prints open/closed, last period, observed through and revision. It
   writes nothing. A standalone work file or ordinary paired file is not
   accepted.
2. `simumonde-paired-market close-east-work FILE PERIOD OBSERVED REV`
   explicitly closes East on that exact published frontier. The output
   gives converted work rows and booked wage units, not wallet contents.
3. Re-run status and pass the new frontier to
   `simumonde-paired-market settle-closed-east FILE PERIOD OBSERVED REV`
   for exactly one due **paired** economic period. Centre's usual
   paired posting can also run. The report gives the due time, East
   wages paid and East freight quantity (zero while closed).

An older revision is rejected, even when both displayed times match.
Repeated commands need a new frontier, and a second closure is refused.
Use one serialized writer. Neither command can transfer or revive a
second work owner; that remains an explicit quiescent handoff before the
paired file is created.

### Open-East recruitment (Rust API)

`advance_open_east_recruitment` can recruit one existing Centre employee
at the paired due boundary. It uses the actual East layout's openings,
roads, stable resident IDs, observed homes and activity, plus a matching
quiescent Centre work capture borrowed at that frontier. It skips those
still at work, with retained work credit, or whose home is not nearer
East. Eligibility does not transfer any old Centre claim or import its
work columns. East's post-wage cash must cover one more six-unit employee
reserve before its same-period freight purchase. This does not compose
live Work intent with the joined Food-travel projection, or model
autonomous suspension, layoffs, or recruitment from unemployment.

The independently measured archive case hires the only eligible fourth
worker at the due boundary and sets aside six units before buying six
food units. In continuous and reopened snapshots the old Centre claim
remains due, and replay at that boundary changes nothing.

### Close and reopen staffed East in the joined owner (Rust API)

`close_east_work_with_joined_navigation` can accept an aligned live
historical East layout from which the paired file has already witnessed
both Food queues. The paired file must hold the transferred East work
credits. All current East workers must be stationary, physically arrived
in East with Work intent and positive owned credits; everyone else in
this profile must be in Food intent. It closes actual native East
capacity, converts owed wages under East, and makes those workers idle
in one publication. The caller must retire the original movement owner
after success. Both wait ages are intact at the closure boundary; the
first normal closed service frame then abandons the East waits.

After reopen, `reopen_staffed_east_retail` restores the verified physical
retail capacity, not Work intent or fresh credit. Use the current joined
frontier to guard the action. The joined continuation can serve the East
queue again and then pay its original creditor at the due period. The
bounded profile does not reconstruct jobs or needs of an arbitrary World,
restart work accrual after reopening, or transfer an active work controller
outside this handoff. Old travel and work-only formats remain distinct.

### Autonomous Food outlet decision (Rust API)

`dispatch_joined_food_choice` takes one resident and the current joined
frontier, not a market selection. The bounded Food-intent action uses the
same authoritative wallet/aid checks as retail, current stock and price,
physical opening and the live road graph. It chooses the lower historical
distance-plus-price score, with Centre winning a tie, and dispatches a
native route. A different destination clears just that resident's old
service wait. Selection itself never posts a sale; native physical arrival
on a later step applies the charge at most once.

For the unstaffed joined profile, `set_unstaffed_joined_east_open` publishes
physical East capacity and its economic policy together. The same
decision can choose Centre after restoring a closed East. These checks
match the autonomous outlet choices and settled sale outcomes in the
v0.4.126 multi-market reference. Native dispatch uses the deterministic
outlet centre rather than the old randomly sampled service point. This
is the Food decision branch, not full World priorities, periodic decision
scheduling, or exact historical tick-for-tick route parity.
