# Native household town scenario (pre-V1)

This executable uses the actual scheduled household owner and one durable
town file. It starts with two residents, an ordinary workplace and two
food markets. It is not the complete world or the separate fiscal/payroll
owner.

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-town
target/debug/simumonde-town init town.bin
target/debug/simumonde-town workplace town.bin close
target/debug/simumonde-town advance town.bin 1
target/debug/simumonde-town status town.bin
target/debug/simumonde-town advance town.bin 9
target/debug/simumonde-town workplace town.bin open
```

The closure releases the scheduled worker. On the first scheduled step, the
other resident's queued purchase is served at the central market. Over the
following steps the first resident reaches and buys from the east market,
with a household transfer. Each successful command emits one JSON state
with simulated time, workplace capacity, the two inventories/accounts,
the household transfer total and both residents' IDs, movement positions,
activity codes and wallets.

Supply an existing compatible file for `status`, `workplace` or `advance`.
Every command starts a fresh process, so the file is the only continuation.
`advance` accepts 1–64 steps of 0.2 input seconds (2.4 simulated seconds
per step at ×1). It stages all requested steps in memory before saving the
whole town file atomically. `status` does not write. `init` refuses to replace
any existing file, including an incompatible one; run it in a trusted local
folder with hard-link support.

The scenario has a fixed layout, population and external inputs. It does
not expose payroll, clinics, other services, a browser interface or general
legacy save compatibility. Commands use a single local writer; do not run
two processes that change the same file concurrently. There is no receipt
journal: repeating `advance` runs additional steps, and recovery after
power loss is not qualified.

## Atomic capacity batches

Inspect all three configured buildings or change several in one command:

```sh
target/debug/simumonde-town capacity town.bin
target/debug/simumonde-town capacity town.bin workplace=close central-market=close
target/debug/simumonde-town advance town.bin 10
target/debug/simumonde-town capacity town.bin workplace=reset central-market=open
```

Names are `workplace`, `central-market` and `east-market`. `close` sets
capacity to zero, `open` sets it to the scenario's configured positive
limit, and `reset` removes the override. Each building can appear only
once. An invalid target or duplicate rejects the whole batch without
writing the checkpoint. With no edits, the capacity command only reads.
The JSON result includes the capacity of each building, IDs of workers
released by this batch and the number of cancelled waiters at each market.

Closure takes effect at the current simulated time. In the initial
scenario a joint workplace and central market closure releases the worker
and cancels the existing central queue; advancing then allows the resident
to buy at the open east market. Reopening does not restore cancelled
requests or reverse completed sales. The original `workplace` command
and its output remain unchanged.

## Payroll-funded scenario

Use a **new, separate checkpoint** for the paid scenario. The regular town
commands do not accept this file, and the paid commands do not migrate or
overwrite a regular town checkpoint.

```sh
target/debug/simumonde-town paid-init paid-town.bin
target/debug/simumonde-town paid-capacity paid-town.bin workplace=close central-market=close
target/debug/simumonde-town paid-advance paid-town.bin 1
target/debug/simumonde-town paid-status paid-town.bin
target/debug/simumonde-town paid-advance paid-town.bin 9
```

Both residents start without cash. The farm owes resident 2 three units
but has only two; the clinic owes one and can pay it. The first step
credits three units to the household partner's live wallet and leaves
one unit of farm debt. The hungry worker released by the capacity batch
walks to the east market. At the tenth step the household transfers the
three paid units to cover the purchase, while the central market remains
untouched. The `payroll` object shows debtor cash, cumulative wages paid,
and the remaining claim for resident 2. `paid-status` reads without
advancing or settling anything. Capacity commands retain the regular
capacity JSON contract and do not settle wages.

This fixture settles pre-existing claims only; it does not accrue new
wages, unify employer and outlet cash, run public appropriations or mark
simulation commands as exactly-once. As with the regular town, use a
single local writer. A repeated advance is another advance.

## Replay-safe paid advances

For a paid town that must tolerate retrying a lost response, start an
explicit receipt session from an existing paid checkpoint. Prepare any
capacity changes in the source first:

```sh
target/debug/simumonde-town paid-init paid-source.bin
target/debug/simumonde-town paid-capacity paid-source.bin workplace=close central-market=close
target/debug/simumonde-town paid-receipt-init paid-session.bin paid-source.bin
target/debug/simumonde-town paid-receipt-advance paid-session.bin town-step-key-0001 1
target/debug/simumonde-town paid-receipt-advance paid-session.bin town-step-key-0002 9
target/debug/simumonde-town paid-receipt-advance paid-session.bin town-step-key-0001 1
target/debug/simumonde-town paid-receipt-status paid-session.bin
```

The new session snapshots the source without modifying it. An advance
atomically publishes both its town state and receipt in the same file.
A retained key and the same step count returns `"outcome":"replayed"` and
the original state, not the current snapshot; use the status command to read
the current state. Reusing the key with a different step count is an error.
Use a fresh 16–128 character key made of letters, digits, hyphens or
underscores for every new advance. The bounded core journal retains at
most 1,024 results; don't retry a key after it has aged out.

Only this explicit single-writer mode stores advance receipts. It does
not accept other paid commands or mutate capacity after initialization.
Town status uses a disposable sibling staging directory and does not
rewrite the live session. Neither the source nor a staging file is a
second journal. The usual local filesystem and power-loss limits apply.

## Explicit upgrade of a V1 town file

The old ordinary and paid town payloads saved the job and workplace but
not the employer identity. The CLI will not infer that identity. For
the fixed two-resident scenario, supply one trusted assignment per stable
ID and a **new output path**. These are examples only; confirm the
employers recorded by the original operator before running them:

```sh
target/debug/simumonde-town migrate-v1 old-town.bin town-current.bin 1=farm 2=central-market
target/debug/simumonde-town paid-migrate-v1 old-paid.bin paid-current.bin 1=farm 2=none
```

Allowed labels are `none`, `farm`, `clinic`, `central-market`,
`admin` and `east-market`. Order is irrelevant, but the two IDs must be
distinct and every assignment must agree with the saved job and, for
market jobs, the saved workplace. The source remains unchanged; existing
destinations, invalid assignments and non-V1 inputs are rejected.
Continue with the corresponding ordinary or paid commands using the new
destination. Already-wrapped receipt sessions are not migrated by this
command. To start receipt tracking after upgrade, use the upgraded paid
file as a source to create a fresh receipt session.

## Ordinary employment controls

Use the stable resident ID shown by `status`, not a zero-based slot.
These commands apply only to the ordinary household-town file:

```sh
target/debug/simumonde-town init work-town.bin
target/debug/simumonde-town assign-job work-town.bin 2 east-market east-market
target/debug/simumonde-town job-status work-town.bin 2
target/debug/simumonde-town advance work-town.bin 51
target/debug/simumonde-town job-status work-town.bin 2
target/debug/simumonde-town capacity work-town.bin east-market=close
target/debug/simumonde-town release-job work-town.bin 2
target/debug/simumonde-town assign-job work-town.bin 2 farm workplace
```

Supported role/building pairs are `farm workplace`,
`central-market central-market`, and `east-market east-market`. The current
job, employer, building, position and destination are reported without
changing the existing status output. Assigning the identical role and
building again or releasing a resident who is already unemployed does
not rewrite the checkpoint. A changed assignment schedules the resident's
normal decision; it does not teleport them or open a closed business.
The demo advances several steps because resident 2 starts far from the
observer and follows the ordinary distant-agent schedule.

The owner rejects invalid roles and attempts to change an active worker or
discard accrued work. This is a fixed-scenario administrative operation,
not an automatic hiring market. It does not pay, update payroll receipts or
open the distinct paid/receipt-mode files.

## Earned work and later wages

The paid-worker fixture is a **separate** checkpoint from the ordinary
town, pre-existing-claim paid town and receipt session. It starts with a
hired resident just outside the farm workplace, two units of farm cash,
and no indexed debts or resident cash:

```sh
target/debug/simumonde-town paid-worker-init earned-work.bin
for n in 64 64 64 29; do
  target/debug/simumonde-town paid-worker-advance earned-work.bin "$n" || break
done
target/debug/simumonde-town paid-worker-status earned-work.bin
target/debug/simumonde-town paid-worker-advance earned-work.bin 1
target/debug/simumonde-town paid-worker-advance earned-work.bin 1
```

Each step takes 0.5 input seconds (six simulated seconds at ×1).
The resident first travels to work, then accrues residual work time on
site. At tick 222 completed work posts a farm debt of three units, with
no payment that step. Tick 223 settles two units from the available farm
cash into the worker's wallet, leaving one owed. The `worker` object shows
the worker's stable ID, employer, destination, residual seconds and
remaining farm debt, and `payroll` shows actual cash and wages paid.
The amounts are simulation units, not real currency.

Each advance validates 1–64 steps before publishing the one updated
checkpoint. Status does not rewrite it. This fixed scenario does not
supply an operator treasury or automatically refill employer cash.
It does not accept ordinary, paid or receipt-session files, and it has
no command receipt journal of its own.

## Single-market food queue: live affordability

The native scheduled single-market service recalculates eligibility from the
resident's wallet, a trusted paired household wallet, or usable municipal
food aid, rather than treating a caller's positive access hint as money.
Direct or household funds can preserve waiting through a stock outage. Aid
requires an open, stocked market, in line with the archived eligibility
check. The decision reads funding before motion; FIFO admission checks it
again against the live population after motion. The purchase still validates
its accounts at commit.

For historical case 273, the known-hash v0.4.126 archive's
`tests/service-capacity.test.mjs` passes the insolvency/eligibility case.
The numeric observations in
`fixtures/household-market-solvency-v0.4.126.tsv` were collected by putting
one food-seeking resident inside the central market with the route completed:
first wallet/stock 0/0 at simulated time 28800, then 100/0 at 28810, then
one unit of stock at 28810.25. Only the funded stock-out frame adds a queue
entry, with the current timestamp. Replenishment makes one sale, preserves
money, reduces the gameplay hunger meter from 90 to 48, and clears the entry.
The Rust test uses the real scheduled service and checks these observations,
including 0.25 simulated seconds of native waiting. This is scoped to the
single-market queue, not full World or medical behavior.

### Close and reopen an independently scheduled market

Use `MobilityWorld::edit_household_market_capacity` when the caller owns a
single market's service queue and configured building. Setting its capacity to
zero clears its food requests at the current clock, including while paused;
the usual building-capacity operation also clears that building's admission
queue. Resetting the capacity with `None` restores its configured default;
inactive time does not create purchase credits. Use the existing two-market
town operation when workers or more than one market must be reconciled.

Case 275 of the known-hash v0.4.126 archive was replayed against the real
JavaScript `World`: three solvent arrivals queue in the first service frame,
the closed market performs no sale after restore, and a reopened frame
serves all three. The native regression closes while paused, saves without
another step, then tests closed and reopened service forks from the same
durable state in a fresh matching world. The archived internal service call
does not advance other resident decisions. The native regression compares
the resulting observable purchases against `fixtures/household-market-close-restore-v0.4.126.tsv`.
It also checks immediate cancellation, unchanged balances and clock, no
carry-over wait on reopening, and rejection of an unknown building or
out-of-timeline queue without mutating capacity. This is a market-specific
operation: no employment closure or general legacy World parity is claimed.


### Rejouer une décision de service incorporée au fichier

Avec `legacy-full`, `ClinicWorld::create_planned_service_continuation` écrit
un nouveau fichier qui associe l’état natif à **un seul pas futur explicite**.
Chaque rang du même ensemble d’identifiants stables contient une décision
externe fournie par l’appelant, avec la durée et la vitesse demandées.
`recover_and_step_service_continuation` reçoit le propriétaire configuré
neuf, refuse toute structure inconnue avant reprise et retourne le résultat
de ce pas avec le nouvel état. Il ne consulte pas de service externe,
n’écrase pas la sauvegarde et ne déduit pas de décisions ni de données patient.
Ne pas assimiler ce fichier au format World v3 ou à l’ancien fichier natif
sans plan. Rejouer deux fois le même plan restaure deux instances distinctes ;
l’application d’un effet externe signalé reste à la charge de l’appelant.

Pour exécuter ce fichier dans un processus neuf, construire le binaire
optionnel :

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-historical-game-receive
target/debug/simumonde-historical-game-receive planned.bin new.bin < layout.txt
```

Le fichier ASCII commence par `simumonde-historical-game-layout-v1`, suivi
de `agents N`, `venue X Y LARGEUR HAUTEUR` et, si nécessaire, de lignes
`place X Y LARGEUR HAUTEUR CAPACITÉ` dans l’ordre exact du scénario.
Ce récepteur prend en charge les identifiants générés de 1 à N, au
maximum 4096 agents et 64 lieux. Le plan doit provenir du producteur
Rust décrit ci-dessus et être reconnu par l’opérateur ; ce n’est ni
un lecteur World v3 ni une autorisation d’appliquer des effets externes.
Le programme écrit uniquement un nouveau fichier et rapporte le pas après
publication ; si celle-ci n’est pas confirmée, inspecter le fichier avant de
relancer. Aucune connexion externe ni interface graphique.

Pour préparer ce plan sans écrire un client Rust, fournir une sauvegarde
native sans plan, le même fichier de configuration et une décision
explicite pour chaque identifiant :

```sh
target/debug/simumonde-historical-game-receive --plan original.bin planned.bin decisions.txt < layout.txt
target/debug/simumonde-historical-game-receive planned.bin new.bin < layout.txt
```

Le texte ASCII des décisions commence par
`simumonde-historical-game-plan-v1`, suivi de `step 0.125 1` par exemple :
durée réelle positive, au plus 0,5 s, puis vitesse de 0,25 à 8. Chaque
ligne suivante est `agent ID TRAVAIL SERVICE ALIMENT PARC MARCHÉ LIEUX ÉTAT`,
dans l’ordre 1 à N, sans doublon. Un lieu est `venue` ou l’indice
commençant à 1 d’un `place` déclaré dans la configuration. Les trois
premiers lieux acceptent aussi `-` pour « absent ». Les deux derniers
champs sont des masques décimaux :

- `LIEUX` : 1 demande d’admission, 2 autre marché disponible, 4 marché sélectionné modifié.
- `ÉTAT` : 1 marché ouvert, 2 stock disponible, 4 accessible, 8 attente alimentaire.

Ces données restent la responsabilité de l’appelant. La première commande
n’exécute pas le pas, ne modifie aucun fichier source et refuse une
destination existante. C’est le second processus qui reprend le pas déjà
préparé. Aucun World complet, résultat clinique ni effet externe n’est
produit par ces commandes.
