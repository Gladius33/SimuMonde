# Standalone ordinary household example

Build with only the three required simulation features:

```sh
cargo build --locked -p simumonde-agents --no-default-features \
  --features navigation,behavior,social --bin simumonde-social
```

The example requires no economy, legacy gameplay needs, network, or graphics.
It declines to run if compiled with either the economy or physiology feature
to keep its checkpoint semantics independent. Run each command as a separate
process (on Windows, use the corresponding `.exe`):

```sh
target/debug/simumonde-social init household.bin meeting
target/debug/simumonde-social advance household.bin 1
target/debug/simumonde-social status household.bin
target/debug/simumonde-social advance household.bin 5
```

`init` refuses to replace an existing file. Use `absent` for the alternative
initial condition, on a fresh output file. In `meeting`, the first resident's
contact raises the household bond from 74 to 75 and the second resident chooses
the partner's home in the same tick. In `absent`, the bond stays at 74 and the
second resident chooses a point in the park instead. This is a fixed two-resident
starting setup; both residents' decisions and motion are evolved by the real
scheduled runtime, not printed from a fixture.

The output is tab-separated status with stable resident IDs, exact simulation
time, coordinates, activity, household bond, and social progress. `status` is
read-only. One `advance` is bounded to 1–240 ticks of 48 simulated seconds each.
Use `advance-at-rate FILE TICKS RATE` for the same step at a finite 0.25× to
8× (6 simulated seconds per tick at 1×). The rate belongs to that invocation,
not to the stored preference. The next ordinary `advance` still uses 8×.
Use one writer per checkpoint and a filesystem supporting same-directory atomic
replacement and hard links for no-clobber creation. The file is the native
scheduled household-visit checkpoint: it stores routes, clocks, decisions and
social progress, not the complete historical world or the policies that choose
work and services. The example is not P01 or any medical model.

Run process-level acceptance with:

```sh
cargo test --locked -p simumonde-agents --no-default-features \
  --features navigation,behavior,social --test social_cli
```

The test compares split-process continuation with a single advance, exact
checkpoint bytes and selected tick observations from the archived JavaScript
`meeting` and `absent` cases captured in the iteration 366 fixture.

## Edit a running household from Rust

The library operation
`MobilityWorld::adjust_scheduled_household_bond(resident_id, delta)`
edits the live pair by its stable resident ID, not an array index. It returns
the previous and resulting bond in 0–100; both members read the same value.
An unknown ID or a singleton returns `None` with no state change. Edits do
not consume random draws, move residents, replace a route or change the
decision deadline. Save them with the normal household visit checkpoint.
The next ordinary decision considers the updated relationship.

The numeric fixture `fixtures/household-live-bond-v0.4.126.tsv` comes from
the known-hash historical archive: at 19:00, two paired residents and one
singleton, deterministic seed 1, no work or service priorities. Archived
cases 221–223 were exercised by checking symmetry, bounds and relationship
serialization, then running the actual world with the bond set to 74 or
75. Only the latter selects the partner's home instead of the park. The
native test matches both two-tick traces and compares exact checkpoint bytes
after a resumed versus uninterrupted stronger-bond run. That evidence is
specific to the independently scheduled social behavior, not all World
decisions or P01.

## Edit a saved household from the standalone command

```sh
target/debug/simumonde-social init edit.bin absent
target/debug/simumonde-social adjust-bond edit.bin 2 74 +1
target/debug/simumonde-social status edit.bin
target/debug/simumonde-social advance edit.bin 1
```

The arguments are the stable resident ID shown by `status`, the bond you
expect to find (0–100), and a signed change (-100 through 100). Both members
share the result, clamped to 0–100. The edit never ticks the simulation or
replans a current route; it persists once under the same single-writer rules
as `advance`. A stale expected value, unknown resident, malformed request or
unreadable checkpoint fails without replacing the file. An unchanged bond
does not rewrite the file. The expectation check is not a multi-writer lock.

`fixtures/household-cli-bond-edit-v0.4.126.tsv` records a fresh Node run of
the known-hash historical archive: at 20:00 the partner starts outside contact
range, the resident applies one of five changes, the world is serialized and
reopened, then one real step chooses an ordinary destination. The native
subprocess test compares clocks, shared bond, seed, second resident's actual
motion and destination, activity and decision deadline. A bond of 75 or 100
sends the second resident towards the partner's home; 0, 73 or 74 sends them
towards the park. This isolates only the historical ordinary social decision;
higher-priority World policies are not part of this demo.

## Change a modeled residence without interrupting an active trip

```sh
target/debug/simumonde-social init residence.bin meeting
target/debug/simumonde-social homes residence.bin
target/debug/simumonde-social set-home residence.bin 1 180 120
target/debug/simumonde-social advance residence.bin 1
```

`homes` is read-only. `set-home` edits the saved coordinates for a stable
resident ID within the 2400 × 1600 map. It requires the same validated
household checkpoint and single-writer rules, preserves other residents
and does not tick, move, or immediately replan anyone. A later ordinary
decision uses the new home. A no-op or rejected command leaves the file
byte-identical. This models a home address, not eviction, ownership or
building assignment.

`fixtures/household-residence-v0.4.126.tsv` records three branches from the
known-hash archive. The reference uses its existing v3 save and restore
with edited home fields, not a historical relocation command: after the
real meeting raises the bond, resident 2 travels to the newly stored home
if it changes before the first decision, but an edit after the decision
does not interrupt the active trip across a restart. The native subprocess
test reads homes separately and compares exact clocks, bond, seed, both
coordinates of the real motion and goal, activity and decision deadline.

## Request a real ordinary social trip

```sh
target/debug/simumonde-social init visit.bin absent
target/debug/simumonde-social request-visit visit.bin 2
target/debug/simumonde-social advance visit.bin 1
```

This optional command schedules one actual ordinary trip by stable resident
ID, without advancing time or granting a contact or reward. It is restricted
to residents already resting at their destination, with a social meter below
43, while the simulation is unpaused and the time is between 06:00 and 22:00
(exclusive at 22:00). The ordinary planner selects the park or the partner's
home from the saved bond and must find a route. Existing trips and ongoing
social activities are not interrupted. Retrying an accepted request while the
social activity is active is rejected with the same stored route and draws;
this is not a permanent receipt for use after that activity ends.

The native tests use `fixtures/household-visit-request-v0.4.126.tsv`: the
known-hash archive ran its actual low-social ordinary decision before
advancing the clock, then serialized and reopened for each step. The two
branches compare the planned park or partner-home destination and actual
movement after restart. The explicit command is native; the historical
comparison is with the ordinary decision, not a legacy command or broader
priority policies.

## Run two households in the same scheduled world

```sh
target/debug/simumonde-social init two-pairs.bin four
target/debug/simumonde-social adjust-bond two-pairs.bin 4 74 +1
target/debug/simumonde-social advance two-pairs.bin 1
target/debug/simumonde-social advance two-pairs.bin 5
target/debug/simumonde-social status two-pairs.bin
```

`four` starts two fixed households, resident IDs 1/2 and 3/4. The per-row
bond in `status` comes from that resident's own household. Other commands
use the same IDs and keep the two households separate. The CLI reopens only
verified checkpoints with 2–32 residents and without admission buildings; it
does not infer arbitrary families or change the file format. `meeting` and
`absent` still start two residents.

The first pair actually meets and changes its bond at the first tick. Resident
3 is close to resident 2, not their own partner, so that proximity does not
reward the second pair. With no edit, resident 4 heads to the park. Applying
the example edit instead sends resident 4 to resident 3's home, where their
subsequent real contact raises the second bond. Numeric observations in
`fixtures/independent-two-households-v0.4.126.tsv` come from running the
archived World with the same four synthetic starting conditions, actual steps,
and restarts. The native process test matches both traces, exact decision
order and a byte-identical uninterrupted continuation.

## Enable ordinary decisions for selected residents

```sh
target/debug/simumonde-social init late.bin nightfall
target/debug/simumonde-social advance late.bin 1 4,3,1
target/debug/simumonde-social advance late.bin 1
```

The optional comma-separated stable IDs select who may make a new ordinary
home/social decision for this invocation. Omit the list to use every resident
as before. Selection never stops an omitted person's motion or needs, never
changes their decision deadline as an administrative action, and is not saved
as a persistent policy. Input order does not change processing order. Unknown,
duplicate, or malformed IDs reject the entire advance without changing the
file.

`nightfall` is a four-resident scenario with a tick landing exactly at
22:00. Due residents return home; a resident whose active social trip is
not due continues along their old route. Selecting 4, 3, 1 also
leaves resident 2 on their active social leg; including them on the next
invocation at 22:00:48 permits their overdue ordinary decision.
`fixtures/household-nightfall-v0.4.126.tsv` records the archived World's
actual steps and reloads for both timelines, with resident 2's deadline
temporarily held for the omitted step to isolate that participation policy.
That is an archive test control, not a legacy command or a whole-world
policy. The scoped profile still excludes employment, service, and health
priorities.

## Seed the reduced profile with v0.1 social defaults

`migrate-v01-social PROJECTION NEW_FILE` accepts a deliberately narrow
UTF-8, tab-separated projection, not an archived JSON World or a general
save importer. You must build the projection explicitly. Do not use it as
a replacement for a complete historical save. It rejects extra fields and
unknown formats, never edits the input, and requires a fresh native output.

Example projection (fields are separated by literal tabs):

```text
SM-SOCIAL-SEED-V01
91	7	79152	100	100
1	130	100	150	100	1
2	154	100	154	100	0
```

The second line is seed, tick, simulated seconds, and observer x/y.
Between two and 32 subsequent rows (4 KiB total maximum) contain consecutive stable resident IDs,
position x/y, current goal x/y, and a 0/1 movement flag. The projection
represents only saves whose social state, household trust, weather, and
route state are absent. It does not carry economy, jobs, other needs,
services, mods, histories, or simulation speed. No such input is accepted
or silently consumed. The projection does not guess a rate preference. Select 1× explicitly when
replaying the original archived default.

The native checkpoint preserves those projected columns, initializes
homes and social meters from the saved seed using the historical constructor
draw order, and resumes from that seed rather than the constructor's advanced
RNG. Bond defaults to 60; activity and social progress start at zero;
update and decision deadlines equal the saved simulated time. It starts
unpaused in clear weather. The original archive's omitted speed is 1×;
that speed is verified separately, then the native test comparison
explicitly selects 8× in the archive to match the demo.

`fixtures/household-v01-seed-migration-v0.4.126.tsv` compares the actual
v0.1 deserializer and later real home choices at 22:00, for two and four
residents with different seeds. This is scoped evidence for historical case
51, not general v0.1 World migration.

## Keep the unpaired resident in an odd population

```sh
target/debug/simumonde-social init odd.bin singleton
target/debug/simumonde-social advance odd.bin 1
target/debug/simumonde-social status odd.bin
```

This three-resident native scenario has a real pair (IDs 1 and 2) and an
unmatched resident (ID 3). The numeric `bond` field reports `-1` for no
partner, distinct from a legitimate bond of zero. An edit directed to
resident 3 is refused without replacing the file. They can still take an
ordinary or requested trip to the park. The paired residents can meet and
change their own bond without assigning the third resident a partner.

`fixtures/household-singleton-v0.4.126.tsv` records the archived World's
actual odd-population relationships and movement in two branches, including
an immediate ordinary decision used to compare with the native request.
The comparison covers only the unmatched identity aspect of historical
case 136, not wages or other economy behavior. The native checkpoint
keeps the existing format and allows 2–32 valid stable residents in the
independent profile. The v0.1 projection also accepts an odd population.
The pinned archive’s v1 reader restored exactly one pair and one unpaired
resident from three rows, with defaults checked before changing the trial
rate to the native profile’s fixed 8×. The native CLI and two independent
resume processes match the nine initialization/step observations in
`fixtures/household-v01-three-resident-v0.4.126.tsv`. This is a reduced
ordinary social profile, not whole-World compatibility.
The larger 25-resident archived v1 fixture also checks the initial homes,
social defaults, stable pairing, retained seed and explicit 1× clock
in modern standalone processes. It does not compare the next World
decisions or claim equivalent JavaScript memory use.

## Keep an exact fallback before an experiment

`simumonde-social backup PUBLISHED_FILE UNUSED_COPY` checks the CRC,
opens and validates the standalone household state including no retained
command receipts, and copies the very bytes it checked to a new file.
It never replaces a destination or accepts a reserved staging path.
The copy can be advanced by a different process without changing the
original. Run in a private, quiescent directory; this does not prove
which file the original owner published or guarantee power-loss durability.

`simumonde-social recovery-verify PUBLISHED_FILE EXPLICIT_STAGE` classifies
those two files independently, without changing either. The stage must
use the reserved stage name in the same directory; it is never evidence
that the committed path should be replaced. The report distinguishes
checksum/framing errors from an intact but incompatible household
payload (including a native checkpoint carrying receipts from another
owner). If the committed path is missing, even a valid stage is not
automatically promoted.

Ordinary read and modification commands use the operator’s published
checkpoint path, not a reserved staging filename or a symbolic link.
Inspect a stage with `recovery-verify`, which never resumes it.

`upgrade-native-v1 OLD_FILE UNUSED_NEW_FILE` checks the deliberately
selected **native** V1 household publication and writes a new current
checkpoint. It does not accept historical World JSON or an already
checked V2 envelope; use `backup` instead for a current file. Outer
V1 had no checksum, and old household state without weather still starts
clear. A successful upgrade cannot attest authenticity of an old file.

`fork-advance SOURCE UNUSED_NEW_FILE TICKS RATE [IDS]` runs the requested
advance in memory first and publishes the resulting checkpoint only on
success. It is the same ordinary step as `advance-at-rate`, but keeps the
source byte-for-byte unchanged and never replaces an existing destination.
A refused command leaves no branch file, unlike taking a persistent
backup first and then trying to advance it.

## Review a real v3 stationary household cut on Linux

This separate adapter accepts only an exact, frozen **bare** v0.4.126 World
JSON: no journal, pending compaction, command receipts, declared mod,
regional market, active route, service queue or workplace. The paused flag
must be false and the archived rate 8× (the standalone command's default).
The selected bounded profile has 2–32 residents, at rest in place, with
idle or social activity and no urgent needs. The owner preserves their
positions, homes, relationship values, social meter and exact remainder,
decision and update times, observer, weather, RNG and tick. It never
loads historical code to parse the input. It does not import needs,
economy, services or the original World's scheduler; choose only a
stationary off-duty source. Do not treat the projection as a backup of
the original World.

After building the independent profile above, supply separately recorded
SHA-256 pins for the source and the actual Linux executable:

```sh
python3 -B scripts/migrate-pinned-legacy-social.py world.json \
  --source-sha256 "$SOURCE_SHA" \
  --native-bin target/debug/simumonde-social --native-sha256 "$NATIVE_SHA" \
  > social-review.json
sha256sum social-review.json
```

The review stages a private checkpoint and reopens it using the same
verified executable. It writes no destination. Repeat the command with
the same input pins and add `--publish NEW_FILE --expect-review-sha256
REVIEW_SHA` to publish the reviewed bytes only. An existing destination
is never replaced. If the directory acknowledgement is uncertain, use
`scripts/verify-pinned-social-review.py` with the existing checkpoint, the
independently pinned review file and the independently pinned native binary.
It opens the exact matching bytes only; it neither replays the source nor
proves physical durability. Neither hash certifies the source's authenticity.

To reproduce the archive-backed check, run
`SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip
SIMUMONDE_SOCIAL_BIN=target/debug/simumonde-social python3 -B -m unittest
discover -s scripts/tests -p test_migrate_pinned_legacy_social.py -v`.
The two fixtures preserve the same initial bond and exact fractional social
progress, then compare contact versus separation after one 48-second update
of a selected resident in that profile. This is a reduced replay witness,
not the old global scheduler or every historical household scenario.

Use the separate `--allow-direct-social-trip` option in both review and
publication to select a narrower in-flight profile. It requires at least one
currently moving resident in social activity whose exact final goal is
their current household partner's saved home. Route count, cursor and nodes
must still all be zero, and non-moving residents must already be at their
goals. It preserves the exact in-progress direct position, goal and moving
bit. It does not reconstruct waypoints, blocked travel, a visit to a
different target, or a job or service trip. The reviewed scope has its own
schema and cannot be substituted for the stationary review.
The archive-backed suite also saves two in-progress visits, eastbound and
northbound, after a real legacy World step. It compares the direct trip
positions and the saved goal after two further steps, and checks that two
separate native reopens produce the same bytes as one two-step fork.

### Find the applicable review without starting the engine

Given a separately recorded source pin, run the read-only inspector first:

```sh
python3 -B scripts/inspect-neutral-legacy-source.py world.json \
  --social-source-sha256 "$SOURCE_SHA"
```

A `candidate-social-native-review` result names the exact projection digest
and profile. Use the review command above with the same source pin. Add
`--allow-direct-social-trip` only when `requires_direct_trip_opt_in` is true.
The inspector calls the same projection validator, but does not run a
native executable, create a checkpoint or attest source authenticity.
Exit 2 distinguishes a failed source check from a pinned file outside both
supported household profiles. Neither result authorizes automatic import or
claims coverage of the original World. The browser and general envelope
inspection modes remain separate.

Case 222's archived relation-column rules also apply to this bounded
projection: an absent `householdTrust` column defaults to 60 per slot,
and the inspector reports `household_bonds_defaulted: true`. An explicit
column keeps the exact integral bond values, including integral JSON
numbers such as `60.0`. Malformed or out-of-range values are refused,
not defaulted. The third, unpaired resident retains no partner even
though the last raw column slot exists. The archived and native readers
agree on these relation values, with identical native checkpoint bytes
for omitted versus explicit defaults. Full World round-trip parity is
still outside this proof; historical case 222 remains partial.

### Prepare a standalone review kit for an offline Linux receiver

Keep the standard standalone demonstration archive separate. For a household
review on a machine without the source tree, build the independent social
binary and then package and verify the optional kit:

```sh
python3 -B scripts/package-native-social.py --bin-dir target/release \
  --output-dir dist-social --target x86_64-unknown-linux-gnu --legacy-review
python3 -B scripts/verify-native-social-bundle.py --bin-dir target/release \
  --target x86_64-unknown-linux-gnu --reference-zip "$SIMUMONDE_REFERENCE_ZIP"
```

The verifier builds the kit twice and compares the bytes. It checks every
extracted member and runs the pinned-reference suite with the **extracted**
review tools and executable. The reference ZIP and its test scenarios are
never part of the kit. The receiver follows the included
`LEGACY-REVIEW.md`; Python and the standalone binary are sufficient for the
bounded bare-source review. This does not publish an artifact or qualify
full historical recovery.

Case 224 is narrower than a World replay: it checks that effective
contact raises the household bond once and absence does not. The exact
legacy unit test passes, and the isolated Rust test compares the same
two successive 180-second needs updates. In the native receiving path,
two archived captures retain the resident's older update timestamp.
After a 48-second global step the selected resident has accrued 180
seconds since their last update. The two fresh processes match the
archived bond (61 in both cases), social counter and fractional
accumulator. The second input includes the archived test's direct
repositioning of the partner, not a native teleport or an assertion of
continuous migration of the whole World.

Use the separately reviewed `--allow-direct-home-return` profile for a
direct Rest trip to the resident's own saved home. The inspector reports
`requires_direct_home_return_opt_in`. The two trip profiles cannot be
combined, and both the Python projector and independent Rust reader
refuse a goal for any other home. An archived nightfall decision and
two native restarts agree on the exact positions and arrival at home.
The initial decision deadline is preserved; after arrival, the original
engine can move the deadline as energy recovers. The reduced social
owner does not model that rule, and the differential test records this
difference explicitly. There is no claim of subsequent Rest scheduling
parity or full World recovery.

For the **abstract rest meter**, the separate
`--allow-direct-home-rest-energy` profile enters a distinct native V3
checkpoint shape. It saves each exact f32 energy remainder with the
integer meter, while prior native formats and the home-only profile
still reopen without an energy section. Read it with
`simumonde-social rest-energy FILE`. The two archived directions now
also reproduce the post-arrival decision deadline: settling at exactly
90 does not defer a decision; settling above 90 sets it to the current
simulated time plus 400 seconds. East and north checks exercise both a
fully recovered resident and a resident that crosses 90 after the next
step, with the same bits and bytes after process restarts. This is a
gameplay meter, not a medical model, and does not add the historical
full-day work/service/needs scheduler.

### One checkpoint when households are already on both kinds of journey

The read-only source inspector can report
`simumonde-mixed-household-journeys-review-v1` for one pinned v3 source.
Pass `--allow-mixed-household-journeys` to the migration tool instead of either
single-purpose return/visit switch. Reuse the same switch when publishing with
the review SHA-256. It requires both an active direct social trip to the paired
resident's saved home and an active direct rest trip to the resident's own home.
A destination not bound to the corresponding home, a missing trip kind, or
an unreviewed route/queue fails closed. Each resident's abstract rest meter
survives in the existing native V3 checkpoint; old profiles remain explicit.

The isolated kit's archive test uses the real v0.4.126 decisions on either side
of 22:00: one household member heads to the partner before nightfall and a
member of a second household heads home after it. East and north cuts both
match the archive's four resident records across four native reopenings,
including binary32 positions and meter remainders, clocks and deadlines.
Both split continuations also match one uninterrupted continuation's bytes.
This verifies off-duty direct journeys only, not a joined historical World,
general routing, or the admission and work schedulers.

### Explicit saved playback rate

Existing standalone snapshots keep their default 8× and old wire bytes.
Some historical v3 saves ran at other rates. The pinned source inspector
then sets `requires_saved_playback_opt_in` and reports the exact binary64
rate. Add `--preserve-saved-playback-rate` along with the reported travel
selection when reviewing and publishing. The native V4 checkpoint preserves
the explicitly saved rate in [0.25, 8), without wall-clock catch-up. The
read-only verifier checks the rate by reopening the exact reviewed member.

`simumonde-social playback FILE` displays the saved/default rate as binary64
bits. Plain `advance` uses that saved rate after each reopen;
`advance-at-rate` and `fork-advance` take a one-operation override without
changing the checkpoint's rate. A 0.5 real-input interval advances the
bounded historical clock by 6 times the rate in simulated seconds.
The archived default 1×, fractional 2.75×, and minimum 0.25× cases are checked
against the actual v0.4.126 serializer and stepping code. The optional rest
meter is preserved alongside the setting when selected. The projection still
refuses unknown routes and historical domain or service state
outside its scope; it is not a full World migration.

### Restore a paused source without resuming it

The independent household owner can now take a paused bare v3 cut when the
pinned source inspector asks for `--preserve-saved-pause`. Pass that option
together with any travel or saved-rate flags, both when reviewing and when
publishing. The typed navigation section retains the flag; the reviewer
reopens the native checkpoint and checks it. No historical command receipt
is replayed or dropped: nonempty receipt history is still refused.

Use `simumonde-social pause-state FILE` to see the flag and
`simumonde-social set-paused FILE resume` to explicitly resume the native
file. This command does not move residents, change the speed, or advance
time. `set-paused FILE pause` freezes it again. Repeating either choice is
a no-op. While paused, advance and fork-advance fail without a write, and a
new visit cannot be started. Use a typed backup first to retain the exact
reviewed input. Two archived in-flight cases, at 8× and 2.75×, verify an
unchanged frozen cut and exact native continuation after explicit resume.

### Reopen an off-duty visit that already has road waypoints

A pinned bare v3 source whose moving residents are already on a route to
their exact household partner's saved home can use the separate
`--allow-routed-social-trip` option in both review and publication. The
read-only source inspector names this option; it does not start the
native verifier. The projection preserves an active path's node order
and cursor. Rust requires every node to exist and each consecutive pair
to be an actual road edge. This narrow profile has no closures, services,
unsupported route tails, disconnected legs or work activity.

Two genuine archive-created routes are compared across native process
restarts. The second source has already crossed its first waypoint. The
test verifies positions as exact binary32 values, effective goals,
decision deadlines, RNG state, bond and activity, and compares continuous
with split native checkpoint bytes. It neither manufactures a new route
at import nor qualifies the full historical World or any clinical model.

### Reopen an in-progress own-home route with its abstract rest state

The separate review option `--allow-routed-home-rest-energy` restores a
night return through the original open-road waypoints, with the exact cursor,
decision deadline, and abstract rest-energy integer and fractional carry.
It accepts only journeys to the same resident's saved home. Direct
own-home and routed partner-home options do not accept this profile.
The pinned source and native binary, explicit review digest, no-clobber
publication, and independent read-back still apply.

Two captures from the known-hash v0.4.126 World compare real night
decisions and movement, including a save after a waypoint was passed.
Fresh native processes match the archived position and goal at binary32
precision, exact abstract rest state, clock, and deadline. Split and
uninterrupted advancement produce identical native checkpoint bytes.
An unrelated destination is refused without replacing an existing
checkpoint. This is a household projection, not a whole-world import,
a closed-road recovery, or a medical model.

### Retour au domicile avec une route fermée

Sélectionner explicitement `--allow-closed-road-home-rest-energy` pour
examiner une coupe v3 décrivant un retour hors service vers le domicile,
un trajet, son curseur, le repos abstrait et des fermetures de la
géométrie routière connue. Examiner le plan puis fournir son empreinte
exacte pour publier. Le fichier reste un seul checkpoint du propriétaire
Rust de navigation et de visite, pas deux propriétaires rapprochés.
`simumonde-social closed-roads FILE` relit les extrémités des routes
fermées dans le fichier publié sans le faire avancer.

Le lecteur refuse les arêtes inconnues ou dupliquées et les tronçons
restants qui coupent une route fermée. Les bornes existantes, le refus
des files et capacités dynamiques, et l'absence de règles économiques
restent inchangés. Le profil de retour en routes ouvertes ne devient
pas implicitement compatible.

Dans le test archivé, la fermeture 1–2 change les points
de passage de 0→1→2 à 0→1→6→7→2 avant la sauvegarde. La version native
reprend ce détour déjà choisi, ne prétend pas le recalculer au chargement.
Position, horloge et repos concordent sur sept états, avec lecture après
redémarrage et franchissement du premier point de passage. Aucune
compatibilité de World complet n'est établie.

### Attente de retour au domicile sur la géométrie Base

`--allow-base-home-admission` sélectionne explicitement la coupe Base
pour une capacité positive dérogatoire au lieu `homes` et une file
non vide. La file, son ordre, les deux dates de contact, les trajectoires
directes et le repos restent dans le même propriétaire Rust. L’empreinte
du plan relu est indispensable pour publier. Relire le fichier par
`base-status`, `base-home-waits` ou `base-rest-energy`. Les fichiers
ordinaires à zéro bâtiment ne sont pas ouverts par ces commandes ; le
lecteur normal ne charge pas la coupe Base. `base-fork-advance` reprend
vers un nouveau chemin, sans modifier le fichier source.

La capacité physique et la convention de repos historique restent
distinctes. Dans le test à deux résidents, le premier voit son attente
renouvelée après reprise. Il reste physiquement dehors au pas 3, mais
accumule le repos abstrait associé au rayon historique d’arrivée.
Au pas 4 il entre après la sortie de l’autre résident. Les positions,
les dates de la file, les compteurs d’énergie et les prochaines décisions
concordent avec le lecteur archivé. Aucune file de service, règle
économique, décision clinique ni migration du World complet n’est comprise.
