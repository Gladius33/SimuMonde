# Compatibility diagnostic for a legacy v3 save

Build the actual validator and run the Python frontend against an original
`World.serialize()` JSON file:

```sh
cargo build --locked -p simumonde-agents --features legacy-full --bin simumonde-legacy-economy-import
python3 scripts/import-legacy-economy.py legacy.json \
  --engine target/debug/simumonde-legacy-economy-import \
  --check-regional-town --known-layout v0.4.126-central --fresh-local-counters
```

The check opens only the input. It never writes a checkpoint, even to a
temporary path. It runs the seed's actual frontend projection, native typed
restore and joined checkpoint payload encoding. It checks compatibility with
that target, not destination permissions, successful publication, or future
operations. `--seed-regional-town NEW` is a separate, no-clobber action.

The single JSON diagnostic uses schema `simumonde-legacy-compat-v1`. Its status
is `compatible` (exit 0), `incompatible` (exit 2, first failing stage and
bounded reason), or `unavailable` (exit 2 for source access or engine failure).
Stages are `source`, `journal_validation`, `json`, `receipt_handoff`,
`economic_projection`, `joined_projection`,
and `native_validation`. The capability labels describe the target, not fields
accepted from an incompatible input. Invalid command-line usage follows normal
CLI error reporting. The untrusted input is bounded to 16 MiB.

| Category | Joined Central scope |
|---|---|
| Input and layout | UTF-8 v3 JSON, no duplicate JSON object keys; fixed vanilla Central layout and native playback speed 0.25–8, same stable receiving IDs; original active roles or explicitly released residents |
| Regional economy | Central account, original wage debtors, Farm/Clinic balances and essential funding, treasury, ledger sequence and tax/period frontier; alternate market or unsupported lifecycle refused |
| Navigation | Exact binary64 world clock (including seconds with a fractional part), exact legacy resident geometry, route cursor/waypoints, road closures; invalid remaining road legs, including exit to the destination, refused |
| Admission | Central positive capacity override and bounded FIFO, or explicit administrative Central closure with empty queues; other places refused |
| Retail service | Active, eligible Central FIFO with exact wait times, not other service channels or unavailable/ambiguous outlets |
| Omitted or reinitialized | Full historical ledger rows, unsupported World state outside the projection, market-local counters not derivable from global history; declared fresh counters required |

Economy projection output and standalone East/regional seed paths are separate
capabilities. This command neither validates those targets nor promises full
legacy World migration.

## Subsecond clock coverage

The archived v0.4.126 serializer emits tick 1 at **28801.2 s** after one
ordinary `World.step()` from the default 28800 s start. The joined importer
now preserves that exact motion clock rather than refusing all nonintegral
world times. The independent fiscal engine continues to observe the floor of
that time, and the typed join rejects an incompatible fiscal second. FIFO
timestamps are checked against the exact motion instant. The historical
`lastEconomyAt` must still be a supported integral period frontier; a
fractional frontier (for example after the historical catch-up cap) is
refused. Standalone fiscal import still requires integral observed time.

The change uses a separate internal fractional-time import frame. Existing
integer import frames v1–v3 are still readable, and the final native
checkpoint format is unchanged. Advancing the native town continues its own
fixed-base stepping contract; it does not turn it into the historical
scheduler.

To test a freshly serialized archived first tick, use Node.js 24 and run:

```sh
cargo build --locked -p simumonde-agents --features legacy-full \
  --bin simumonde-legacy-economy-import --bin simumonde-regional-town
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
SIMUMONDE_LEGACY_IMPORT_BIN=target/debug/simumonde-legacy-economy-import \
SIMUMONDE_REGIONAL_TOWN_BIN=target/debug/simumonde-regional-town \
  python3 -m unittest discover -s scripts/tests -p test_import_legacy_fractional_clock.py
```

The check compares timestamp bits and final bytes after a split/restart with
a continuous native run, and verifies that damaged clock data publishes no
destination. The reference ZIP and generated save remain outside Git.

## Released residents and outstanding wages

The Central importer accepts a real historical release that sets both the
current job and employer to zero. A resident may retain the original layout's
active role or be explicitly unemployed; a new or changed active role is
still refused. The ordered resident projections and fiscal assignments must
agree before publication; an active workplace is never inferred.

In the archived test, the Farm owes three units, the resident is released
through `World.assignEmployment`, and the Farm receives enough cash to settle
its original claim. At the next due period after native restart, the resident's
wallet rises by exactly those three units, debited to the Farm rather than a
new employer. A later tick does not pay it twice. This is projection of saved
employment and arrears, not implementation of historical hiring in the native
town. Run the same archive/binary test command as above with
`-p test_import_legacy_released_roster.py`.

## Closed-road exits

For an unfinished waypoint route the importer checks access to the next
junction, remaining road edges, and the final junction-to-goal exit against
the saved closures. If all waypoints have already been passed (including a
direct route with no waypoints), it checks the actual position-to-goal leg
instead. It never replans, invents new waypoints or treats an already traversed
road segment as a pending movement. The archived closure operation leaves a
final leg of at most two metres alone; this migration preserves that exception.
Unreachable routes retain their existing separate checks.

The archived test closes edge 1–6, produces the real detour through 6 and 7
and verifies the open exit is retained across process restart. Changing only
the goal to create a crossing exit, or replacing the tail with a crossing
direct leg, fails diagnosis and leaves any published destination unchanged.
Run the same archive/binary test command as above with
`-p test_import_legacy_road_exit.py`. This checks the receiving geometry and
restart, not full historical movement equivalence.

## Resuming a historically paused town

An archived v3 snapshot paused through the historical administrative command
opens paused. The native town shows this in `status` and refuses `advance`
and `split` while paused without writing the source or creating a destination.
With the same layout prefix used at import, explicitly select the wanted state:

```sh
target/debug/simumonde-regional-town --legacy-central 4 status imported-central.sim
target/debug/simumonde-regional-town --legacy-central 4 set-paused imported-central.sim resume
target/debug/simumonde-regional-town --legacy-central 4 advance imported-central.sim 1
```

`set-paused ... pause` freezes it again. Repeating the current selection
does not rewrite the checkpoint. Pausing or resuming only changes that flag:
no wall-clock catch-up, payroll, movement or queued service occurs until an
explicit simulated step. The native continuation format is unchanged.

Run the archive/binary test command as above with
`-p test_import_legacy_paused_town.py`. It creates a real v3 checkpoint via
the archived backend's local pause command, imports it near a fiscal
boundary and checks that an unpaid archived Farm claim posts once after
explicit resume and sufficient native advancement, not during the pause.

## Non-default playback speed

The joined importer retains the historical playback speed as a bounded
binary64 setting (0.25–8, inclusive). Native `status` and `compare` report
it. Each explicitly requested town step advances **0.5 simulated seconds
at speed 1**, scaled by the stored rate (for example 1.375 simulated seconds
at speed 2.75). No time is inferred from elapsed wall time between commands.
Pause freezes the clock without losing the saved setting; resume does not
itself advance the simulation. Native steps are not historical browser
frames, and the standalone fiscal and East projections are unchanged.
If an otherwise supported v3 JSON save omits either setting, the joined
importer defaults the absent `speed` to 1 and the absent `paused` flag to
false, independently. Explicit values are still validated, including
rejection of null; this is a projection of the two historical settings,
not general v0.1 save import or full historical World equivalence.

Writable default-rate files still use the same v2 bytes. A non-default rate
uses a bounded v3 extension; this reader also keeps v1/v2 readability and
interprets older files without a rate as speed 1. Older binaries do not
understand the new non-default extension.

Run the archive/binary test command as above with
`-p test_import_legacy_playback_rate.py`. It sets speed over the authentic
archived local backend and verifies the exact saved fractional time, native
clock progression, split/restart artifact bytes and invalid-value rejection.
It also imports unchanged v3 serializer bytes for the archived case's
explicit speed 8/pause true and both absent settings, as well as either
setting absent alone, comparing these two fields with archived deserialization.

## Administrative Central closure

A historical v3 save produced by setting Central's capacity to zero can be
imported if neither Central admission nor food service is still queued and
there is no unsettled live work. A closure may leave residents inside and
already-posted wage claims outstanding. Native restore derives the
closed policy from the actual stored capacity; residents cannot enter or be
served, and fiscal periods do not restock that outlet. Existing wage claims
still obey their original debtor and are not suppressed by closing capacity.

This is not a migration of East, economic suspension, liquidation, or an
ambiguous snapshot containing queue entries at a closed site. No pending queue
is discarded during import. The existing typed native capacity-reset operation
can reopen the outlet; there is no new operator command in this tranche.
The internal bridge uses a distinct closure-frame version instead of changing
what zero meant in old frames. The native checkpoint format is unchanged;
older joined binaries still reject a closed-capacity replay.

Run the archive/binary test command as above with
`-p test_import_legacy_closed_central.py`. The archive really queues an
entrant at a full market, clears it on administrative closure, and converts
work into a Central wage claim. The native run verifies closed capacity,
zero queue grants or sales, no freight, and settlement of that claim once
across a process restart.

## Historical base plus journal

A historical base JSON is not necessarily the latest saved state. Legacy JSON
operations now refuse a base with a nearby `.journal` unless the exact sibling
is explicitly included in the joined Central mode. An existing `.compact` intent is refused by
default; the separate, explicit predecessor proof below is the only supported
exception. Do not copy just the base to hide its companion or
move/repair the original archive with this tool.

On frozen local inputs from the stopped v0.4.126 backend, use:

```sh
python3 scripts/import-legacy-economy.py state.json \
  --legacy-journal state.json.journal \
  --engine target/debug/simumonde-legacy-economy-import \
  --check-regional-town --known-layout v0.4.126-central --fresh-local-counters
```

For final publication into an unused native path, replace
`--check-regional-town` with `--seed-regional-town imported.sim`. Replay is
in memory only, followed by the same typed Central validation. Neither run
edits, repairs, truncates or promotes any historical file. The diagnostic
includes `journal_records` once the selected chain is verified. Standalone
base copies without sidecars remain supported, but this tool cannot prove
that a detached copy includes all the original sidecars.

Explicit journal replay uses **Node.js 24** in addition to Python and the
native validator. The repo's bounded data-only decoder uses the exact archived
JavaScript JSON serialization for SHA-256 predecessor/digest and sequence
checks; those checks detect inconsistent records, **not authenticity**.
It does not load or execute archived code from your files. Inputs have a
16 MiB limit each, at most 63 complete journal records, and the same v3
resident population and known columns throughout. Both bounded full columns
and ascending sparse indices are supported. A truncated line, duplicate key,
wrong chain, unsupported field, active writer or unselected pending compaction fails
closed. No `.compact` repair or rollback is attempted.

Use frozen regular files, not symlinks. When an archived save's normal
`.lock` marker exists, systems with advisory `flock` verify and hold a
nonblocking shared lock during capture. An active writer is refused; a marker
left by a clean exit is not itself a writer. Where this advisory lock cannot
be checked, use fresh frozen copies of **both** base and journal taken after
the historical service stops and compaction is resolved. No check can make
an uncooperative concurrent filesystem writer trustworthy.

To reproduce the test with the private SHA-verified archive and both built
native CLIs, use the same archive/binary test command as above with
`-p test_import_legacy_journal.py`. The real historical producer writes a
base and sparse/full records; replay produces native bytes identical to a
direct live serializer snapshot, including after process restart.

For envelope identification without replay or engine use, see the [read-only
legacy source classifier](legacy-interface-catalog.md#read-only-classification-and-observed-recovery-surface).

## Retained historical command receipts

The archived backend may retain a command fingerprint and response for a
durable idempotency key. A Legacy World JSON by itself can omit the receipt
field entirely, and an archived backend checkpoint can have an empty history.
But **no native seed is produced** if the selected authoritative state contains
retained or malformed receipts, whether found in the base or obtained after
verified journal replay. The Central diagnostic reports `receipt_handoff`
with a fixed incompatibility reason and, for structurally valid retained rows,
a bounded count. It never prints keys, digests or saved responses.

An archived receipt is not a native regional command receipt. Importing
balances without its duplicate-command contract would make a later retry
ambiguous; neither `--fresh-local-counters` nor the known-layout flag grants
permission to drop receipt history. There is no receipt-discard option.
The separate read-only default economic projection summarizes balances only;
it does not create continuation authority or replay a journal. Journal replay
also refuses a record claiming to shorten the archived retained history,
because the observed FIFO can replace entries once full, not clear them.

Run the archive fixture with `-p test_import_legacy_receipt_handoff.py`.
The actual v0.4.126 backend pays a synthetic closed Central wage once and
returns the same response on identical-key retry; both the genuine historical
record and a historical standalone checkpoint containing that receipt are
refused. The native handoff still needs a compatible command/receipt owner
and proof of exact historical replay without reposting before it can support
these states.

## Explicit pending-compaction predecessor proof

A frozen v0.4.126 save interrupted after syncing its intent but **before**
replacing the base checkpoint can be materialized in memory with both
original, explicitly selected siblings:

```sh
python3 scripts/import-legacy-economy.py state.json \
  --legacy-journal state.json.journal --legacy-compaction-intent state.json.compact \
  --engine target/debug/simumonde-legacy-economy-import \
  --check-regional-town --known-layout v0.4.126-central --fresh-local-counters
```

The original regular lock marker is required: verification holds a nonblocking
shared advisory lease while capturing the three regular, unchanged files and
refuses an active writer. The intent must name distinct predecessor/successor
digests. The still-published raw base must match its predecessor, and the
nonempty, complete journal bytes must match its recorded journal digest.
The exact ordered chain is verified under the same payload and byte bounds
(up to 64 records for this explicit boundary, 63 otherwise). The exact
materialized successor must itself hash to `next` before the ordinary typed
compatibility check. Neither the marker nor a digest by itself establishes
authority or authentication.

Without a retained predecessor copy, an already published successor
cannot be independently verified by this operation. The explicit successor
proof below is a separate choice; there is no fallback between branches.
Neither path resumes or repairs historical compaction, substitutes a path,
or touches the originals. If valid and supported, the only publication option
remains `--seed-regional-town NEW`. Retained historical command receipts still
refuse that native handoff, even after a successful compaction proof.

Run the fixture with `-p test_import_legacy_compaction_predecessor.py`. The real
archived writer reaches its default 64th delta before interruption, and the
native result matches a direct archived serializer snapshot byte-for-byte,
including after restart. Separate actual successor-phase and retained-receipt
fixtures are refused.

## Published successor with a retained predecessor copy

If the historical base was already replaced but its original journal was
not cleared, the published base is supported **only** if you independently
retained the exact previous base file. Pass it explicitly as evidence:

```sh
python3 scripts/import-legacy-economy.py state.json \
  --legacy-journal state.json.journal --legacy-compaction-intent state.json.compact \
  --legacy-compaction-predecessor retained-previous.json \
  --engine target/debug/simumonde-legacy-economy-import \
  --check-regional-town --known-layout v0.4.126-central --fresh-local-counters
```

The current published bytes must match the intent's successor digest, and the
detached copy's bytes must match its predecessor digest. The exact original
journal sibling must still match the recorded digest; the shared lease and
stable file protections are unchanged. The bounded verifier replays from the
copy and requires both the final digest **and exact published bytes** to
match before proceeding to typed Central validation. The copy is not a
migration target or a substitute authority. Success reports
`compaction_proof: verified_published_successor`.

A missing copy or original journal, a cleared journal even with a copy,
an incorrect digest, or a base that is still the predecessor does not select
a fallback. No originals are repaired or rewritten; retained command receipts
remain a hard blocker. This does not discover another native receiving preset
or imply compatibility beyond the supported typed Central scope.

The same `test_import_legacy_compaction_predecessor.py` fixture now preserves
actual archived previous bytes before interrupting the backend just after
successor publication. Native restart agrees byte-for-byte with migration of
a direct serializer snapshot. Genuine journal-cleared and receipt-bearing
variants remain refused.

## Explicit Central + East cash-stage seed

For a compatible v0.4.126 World with exactly one explicit East account, this
is a separate native cash-stage seed rather than a joined Central town:

```sh
cargo build --locked -p simumonde-agents --features legacy-full \
  --bin simumonde-legacy-economy-import --bin simumonde-paired-market
python3 scripts/import-legacy-economy.py paired-world.json \
  --engine target/debug/simumonde-legacy-economy-import \
  --seed-paired-cash paired.sim --known-layout v0.4.126-paired-cash
target/debug/simumonde-paired-market inspect paired.sim
```

The native paired owner receives the two independent market balances and
cursors, shared ordered wallet column, each original market debtor's exact
claims, Farm stock and cash, live road closures, explicit administrative
market policy and the in-period integral time frontier. An employee's present
assignment cannot move an old claim to a new employer. The paired owner
allocates freight once against one Farm stock. No future historical order of
recruitment, Farm production, retail or daily fiscal postings is promised.

This profile accepts only first-day stages and never guesses a split from
mixed global posting counters. An empty ledger requires all three posting
aggregates to be zero. A nonempty ledger is accepted only with the complete
proof below. The profile also refuses unowned treasury/Clinic cash or claims,
other fiscal state, unsupported lifecycle, pause/mods, nonzero unposted work,
retained receipts, and admission or food queues. Positive
nondefault capacity overrides are out of scope. Economic suspension is
not interchangeable with a stored administrative closure. Nonmarket Farm
and Clinic assignments preserve only their debtor class, not gameplay roles.
This is not a World/navigation/retail checkpoint or an alternate receiver
for the joined town. Do not edit historical state to force a compatible
seed. No destination is overwritten.

The privately pinned archived test creates two actual unpaid claims for
the same resident before and after transfer to East. Independent native
processes reopen the seed, verify both original obligations and post the
due boundary over a shared wallet near its cap. Farm stock is consumed once;
a remaining East claim stays with East, and replay at the same instant
does not post again. The test compares continuous and restarted file bytes.
It also rejects malformed or unsupported mixed archives without publication.

```sh
cargo test --locked -p simumonde-agents --features legacy-full \
  --test legacy_paired_cash_owner --no-run --message-format json
# Set the test runner to the executable from the Cargo message for that test.
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
SIMUMONDE_LEGACY_IMPORT_BIN=target/debug/simumonde-legacy-economy-import \
SIMUMONDE_LEGACY_PAIRED_CASH_TEST_BIN=/path/to/compiled-test-executable \
  python3 -m unittest discover -s scripts/tests -p test_import_legacy_paired_cash.py
```

### Complete paired posting history

The paired cash seed can initialize nonzero local counters when the World
retains its **entire** archived ledger, starting at global sequence 1.
The archived writer only retains 96 ledger rows. The seed checks all recorded
positions and their times against the saved frontier, and derives exact
per-market counts from three audited one-posting families:

| Historical row | Native accounting correspondence |
|---|---|
| Unassisted resident food purchase attributed exactly to Centre or East | One market sale and one local posting |
| Ordinary salary paid by exactly Centre or East to a stable resident | Exact employer wage amount and one local posting |
| Farm shipment paid by exactly Centre or East to the Farm | One local posting for the receiving market |

The frontend verifies complete ordering, exact aliases, amounts, agent role,
and agreement with the source's global sales, wage and sequence totals.
The native bridge rechecks the compact row proof and rederives the two counter
sets before creating the actual paired owner. The new local sequences count
postings attributable to each debtor; original global ordinal numbers,
ledger rows and receipts are not native replay receipts.

Truncated, reordered, mixed and ambiguous histories are refused; this
includes household/municipal assistance, closed-payroll settlement, capital
injections and other unrecognized posting types. Do not select, edit, or
renumber historical rows to force a seed. The zero-ledger wire and native
paired snapshot format are unchanged. This initialization does not carry
retail queues or promise identical historical ordering of later periods.

The archive fixture creates genuine sales, salary and freight postings for
both branches and also generates a genuinely truncated ledger by driving the
archived 96-row limit. On the supported sample, the separate native processes
observe Centre sales/wages/sequence 1/3/3 and East 2/6/5 before continuing,
and the next real due period produces identical restored bytes with no
double-posting. Run the existing `test_import_legacy_paired_cash.py` command
above.

### Paired public food aid before the first public posting

Use `--seed-paired-aid paired-aid.sim --known-layout v0.4.126-paired-aid`
instead of the cash options to initialize the native V4 paired owner with
the actual historical public treasury. This profile requires a first-day
frontier with zero prior fiscal and household spending, zero tax revenue and
assessment/budget day, and no retained receipts. Market posting history must
be empty or proven complete as above. The seed retains its exact global
ledger sequence, both local sequences, saved tick, hunger, wallets and trust
for every complete resident pair. Odd populations are refused because the
historical trust column includes an unmatched row. The original source stays
untouched and the output is published without replacing any destination,
only after the typed economic, household and public food-aid owners attach.

Against the privately pinned archive, a synthetic opening treasury of 125
funds the 3-unit shortfall on a 4-unit Centre sale. It reopens with treasury
122, daily aid spent 3, and global sequence 10 (formerly 8). The next
East arrival with a 4-unit shortfall is refused because the reserve is 120.
Independent native processes reproduce both outcomes and match uninterrupted
output byte-for-byte; the old snapshot after spending is refused. This seed
does not reconstruct historic public postings, daily settlement, rescue,
Clinic funding, geometry-derived arrivals, or the rest of World.

### Paired food service with household funds only

Use `--seed-paired-households paired-households.sim --known-layout v0.4.126-paired-households`
for the first-day paired stage when there is no public treasury or prior
household transfer to migrate. This writes the household-funded V3 paired
checkpoint, not a V4 checkpoint with a guessed public ledger. It preserves
the exact population order, wallets, hunger, tick, complete paired trust
and proven two-market histories. Nonzero public treasury, existing
household spending, incomplete pair data and the other unsupported cash
profile conditions block publication.

The actual archived serializer and purchase path produce a 4-unit Centre
sale funded by one buyer unit and three partner units, raising their trust
from 35 to 37. The separately restarted native owner matches the balances,
bond, transfer total and exact Centre posting delta and refuses a subsequent
East purchase without funds. There is no inferred market arrival or replay
of old movements. The joint native Food-travel reader requires canonical
native positions/routes/admission/clock bytes; this importer has not proved
a faithful conversion of those historical structures.

### Require a named administratively closed outlet

A paired seed can require `--require-closed-outlet market-east` (or
`market`). A matching capacity override of exactly zero is required.
A closure of the other market, a positive override, a distress suspension,
a pending queue or retained commands do not satisfy this contract. The
importer and native projection receiver check the selected outlet before
publishing. The scope is the paired economic policy, not navigation's
building occupancy.

The archived East setter converts a 400-second completed work chunk into
one additional unit owed by East and clears the Work activity. In the
synthetic archive comparison, East retains its previous 3-unit claim plus
that new unit, the employee's actual assignment, and its own cash and stock.
Across independent native continuations, the outlet declines an otherwise
affordable sale and receives no freight when closed; settling its existing
debt is still allowed. An explicit native policy reopening restores service
and posts one East sale, with no transfer of outstanding East debt to
Centre. Nothing reopens automatically. Continuous and restarted output
files match byte-for-byte.

### Geometry-qualified paired food waits

Use `--seed-paired-waiting paired-waiting.sim --known-layout v0.4.126-paired-waiting`
for a first-day paired household-service seed with existing food waits.
The historical odd waiting key encodes a resident, not an outlet. Both
saved position and goal must unambiguously be inside the same known
outlet, the resident must be stationary in Food activity with a completed
route, and the typed historical service receiver must verify the live
layout, road closures, opening, hunger and sufficient personal wallet.
Coordinates must be exact at historical float32 precision. Duplicate,
future, medical, unaligned, unpaid or ambiguous waits fail before output.
The bounded replay preparation covers at most 256 stable residents.

This is an observed retail FIFO handoff, not a saved navigation transfer.
The importer checks exact source position, goal, time, observer, movement
flag, route and opening data in a validation-only movement owner and
does not step it. The published file stores the paired customer clock
and precise waiting ages with the existing sole wallet owner; the caller
must supply real, current validated arrivals on subsequent service frames.
It does not invent a historical outlet for a visit that no longer has
corresponding geometry, or claim to reconstruct travel history.

The archived service path records two Centre waits and one East wait.
Both the archive and independent restarted Rust owner serve the earlier
Centre arrival rather than the lower-index resident, serve East
independently, and preserve the unserved Centre timestamp. Equivalent
continuous and restarted native files match byte-for-byte; the old
snapshot is never overwritten.

### Paired first-day food aid with verified prior spending

Use `--seed-paired-spent-aid paired-spent-aid.sim --known-layout v0.4.126-paired-spent-aid`
for a supported first-day paired snapshot after public food spending.
Every posting from sequence 1 must still be retained. Each treasury aid
row must identify the exact stable beneficiary and immediately precede
that beneficiary's same-time sale at one known outlet. The two rows
count at that outlet, and exactly once each in the global fiscal sequence.
The verified aid sum must match the saved day-zero allowance expenditure
and must not exceed 120. The typed receiver also checks that the saved
cash balances admit this chain: it reverses the known wallet, branch,
Farm and treasury movements, checks each assisted sale's exact shortfall
and verifies the treasury's 120-unit reserve. This validates consistency,
not authenticity or unrecorded opening stock.

The archived Centre purchase spends three public units on a four-unit
sale. The native V4 seed restores treasury 122, day spend 3, global
ordinal 10, branch ordinals 5/5, and the original tick/time cutoff. Opening
or replaying that cutoff does not reapply the transfer or rewrite the file.
The next East arrival remains ineligible for a four-unit shortfall,
matching the archived reserve result. Truncated, mismatched, reordered
or unsupported posting families, fiscal rollover, taxes, household
spending and retained command receipts are refused before publication.

### Paired Farm stock and already-produced crops

Use `--seed-paired-production paired-production.sim --known-layout v0.4.126-paired-production`
for the first-day V5 paired production owner. The source must retain its
complete posting ledger. At the archived fixed freight price of one unit,
cumulative production must equal remaining Farm stock plus the sum of
known historical freight to Centre and East. The Farm account must still
cover its historical freight credits. No unrecorded dispositions or
unsupported transfers are inferred. The source must retain the exact
300-second production frontier anchored at the historical opening time.
The supported yield is the archived default or exactly one normalized,
declarative, yield-only API-1 mod. The receiving stock, owner and multiplier
are authoritative; display metadata and worker production schedules are not.

The pinned archive uses a multiplier of 2. At save, total produced is
3, Farm has 1 still in stock, and an earlier 2-unit freight is paid.
Across independent native runs, an early observation cannot grow or
redeliver those crops. The next due period produces 2 more units and
ships 3 units to Centre in one paid freight, matching the archive's
Farm total, remaining stock and balances. Repeating that period leaves the
file unchanged. Incorrect stock, a mismatched mod, a missing ledger prefix,
a due or misaligned frontier, and retained commands fail before output.

## Evidence for archived case 250

The exact test from the pinned v0.4.126 archive ran under Node.js 24.
Its two persisted controls are checked against the Rust receiving process:
the archived serializer's v3 data at 25 residents and seed 17 yields
speed 8 and pause true when explicit, and speed 1 and pause false when
both keys are removed, with each omission also checked independently.
No preparatory normalization or rewriting of the selected input is needed.
[PR 299](https://github.com/Gladius33/SimuMonde/pull/299) received native
validation on Linux, Windows and macOS; the pinned-archive comparison
ran separately on Linux with the private reference. This covers the
assertions of case 250, not general v0.1 input, the rest of the historical
World state, or an approval to change the V1 criteria.

## Audit a frozen historical journal without importing state

```sh
python3 scripts/import-legacy-economy.py checkpoint.json \
  --audit-legacy-journal --legacy-journal checkpoint.json.journal \
  --expect-materialized retained-copy.json
```

This read-only operator path uses the bounded decoder on a stable frozen
base and its explicitly named journal. It outputs only verification
metadata, not a savestate, hashes, paths or values. The last argument is
optional and, when provided, demands byte-for-byte equality with a supplied
separate result file. It cannot certify provenance or native importability.
A pending compaction intent still requires the separate explicit evidence
options and the archived shared lease; the audit does not repair or resume
a historical engine. A private archived test kills an actual v0.4.126
writer just after journal sync before compaction and confirms the frozen
pair reproduces the expected bytes without changing either file. This is
not automatic startup recovery or power-loss durability.

Use `--emit-audit-pins` only when you want to keep private, exact
fingerprints of the checked input buffers and materialized output. No path,
saved value or fingerprint is returned by default. Failed audits never
emit pins. The fingerprints describe the bytes verified at capture, not
identity of a publisher or proof of authenticity.

To verify a later copy, extract and keep only the original `pins` object
from that audit in a trusted private file. Pass it as
`--expect-audit-pins trusted-pins.json` with the explicitly named frozen
base and journal. This checks exact capture bytes, including compaction
companions when present, as well as reconstructed state. A change to
journal whitespace can keep the same reconstructed JSON but still fail
the exact capture check. Successful comparison prints only a match flag;
refusal does not expose pins or state. Trust in that file is supplied by
the caller, not established by the audit.

For the existing `--check-regional-town` diagnostic, append
`--require-capture-pins trusted-pins.json` to bind that native preflight
to the exact captured journal. The data used by the native validator comes
from the same verified in-memory buffer. A pin mismatch is incompatible
at `capture_pins` and does not run the validator. A matching pin is
not enough on its own; the typed native checks and their scope still apply.

Use the same `--require-capture-pins` guard with the existing
`--seed-regional-town NEW` command when applying that joined Central
migration. It checks the exact capture again and passes those bytes to the
typed projection; it never relies on a previous diagnostic having passed.
On mismatch the Rust importer is not invoked and the destination is not
touched. Passing the pin does not skip the typed checks or permit replacing
a destination.

For a bare v3 checkpoint with no unresolved companions, choose
`--require-base-sha256 HEX` instead. A value from a trusted source binds
the entire original file, not just parsed JSON or selected fields. The joined preflight and all existing native seed modes can enforce the
exact pin before typed conversion or destination access. It cannot be
combined with a journal or its capture pin, and it does not apply to
advance, classification, or projection-only commands. It does not change
supported layouts, eligibility, no-clobber behavior, or authenticity.

The legacy clock inspector can use the same private trust evidence without
starting a native importer or exposing the fingerprints. For a bare v1,
v2 or v3 source, pass `--require-base-sha256 HEX`. For a frozen v3 pair,
pass both `--legacy-journal BASE.journal` and
`--require-capture-pins TRUSTED_PINS` to
`python3 scripts/inspect-legacy-world-clock.py BASE`. The latter runs
the bounded decoder on the exact frozen pair and reports only the
materialized clock metadata. A superficially identical but differently
encoded journal is refused by the exact pins. There is no unpinned journal
mode or compaction handling in this inspector; it does not migrate state,
trust the old clock as an authority, or establish recovery of a World.

### Identité d'une source gelée sous Windows

La date de création est utilisée pour comparer les métadonnées du chemin
aux métadonnées du descripteur déjà ouvert : certains CPython Windows ne
donnent pas le même sens à `st_ctime_ns` pour ces deux appels.
Le volume, l'identifiant du fichier, la taille et la date de modification
doivent également correspondre. Avant et après lecture, le même
descripteur est comparé en conservant son contrôle de date de changement.
Les redirections du fichier et les captures qui changent restent refusées.
Ce contrôle ne remplace ni le gel préalable des écritures, ni des
empreintes indépendamment approuvées, ni le verrou exigé pour la
compaction. Voir [le signalement CPython](https://github.com/python/cpython/issues/157671).

### Hand off a frozen displayed clock origin to the neutral runtime

Keep an exact private digest of a frozen **bare World v3**. The source must
explicitly be unpaused at speed 1, without retained command receipts,
journal, lock or pending compaction. This limited handoff leaves the old
file untouched and does not migrate agents, world state, clock debt or
receipt history.

```sh
python3 -B scripts/legacy-clock-origin.py frozen.json \
  --source-sha256 SOURCE_SHA256 --output-handoff origin.sml
python3 -B scripts/legacy-clock-origin.py origin.sml \
  --source-sha256 SOURCE_SHA256 --handoff-sha256 HANDOFF_SHA256 \
  --materialize-clock new-clock.chk
simumonde-clock status new-clock.chk
```

Without a destination the first command reports the plan only; the second
verifies the handoff without needing the original save. Both writes use an
unused name in a private local directory. The old displayed time is bound
exactly as binary64 bits, alongside the old world tick count. The native
scheduler is a separate fresh checkpoint: zero ticks, zero debt and no
receipts. No conversion reconstructs one clock from the other, and no
clock starts simply because the handoff was made.

### Hand off the final clock coordinates of a verified retained pair

When a nonempty `BASE.journal` is present, bind the original base, the exact
journal, the record count and the final materialized bytes using a trusted
[private capture-pins file](#audit-a-frozen-historical-journal-without-importing-state).
Use the frozen pair, not a detached copy of its base. The final state must
explicitly be unpaused at speed 1 with no retained command receipts.
A pending compaction, empty journal, malformed chain or stale pins are refused.

```sh
python3 -B scripts/legacy-clock-lineage.py base.json \
  --legacy-journal base.json.journal --capture-pins pins.json --output-handoff pair.sml
python3 -B scripts/legacy-clock-lineage.py pair.sml \
  --capture-pins pins.json --handoff-sha256 HANDOFF_SHA256 --materialize-clock new-clock.chk
python3 -B scripts/legacy-clock-lineage.py pair.sml \
  --capture-pins pins.json --handoff-sha256 HANDOFF_SHA256 --verify-clock new-clock.chk
```

Keep the original capture pins and handoff digest independently trusted.
The last two commands need neither the base nor the journal and do not replay
or start a clock. The read-only receiving check fails after the scheduler
advances, because it verifies exact **fresh** bytes, not a valid later state.
Only the scope, capture fingerprints and old clock coordinates cross the
boundary. No saved resident state, old receipts, pending recovery state,
or economic rules enter the standalone native clock. The old time and
tick are not the time or tick of the neutral clock.

### Separately attest an empty journal or a pending compaction cut

The `legacy-clock-rotation.py` adapter uses a distinct handoff envelope.
Select the capture mode explicitly. It will not guess another mode or repair
the historical directory.

| Mode | Additional evidence beside the World base, exact journal sibling and trusted capture pins |
|---|---|
| `empty-pair` | Exactly empty journal, with no pending intent. This is compatible with a stable checkpoint after completed rotation, but an empty file alone does not establish how the checkpoint was produced. |
| `intent-predecessor` | The exact pending intent sibling, still-published predecessor, complete pinned journal, and a held read lease on the original lock marker. |
| `successor-with-predecessor` | The exact pending intent, already-published successor, exact retained predecessor copy, complete pinned journal and original lock marker. The replay must reproduce the published successor byte for byte. |

```sh
python3 -B scripts/legacy-clock-rotation.py base.json --mode successor-with-predecessor \
  --legacy-journal base.json.journal --legacy-compaction-intent base.json.compact \
  --legacy-compaction-predecessor retained-base.json --capture-pins pins.json --output-handoff cut.sml
python3 -B scripts/legacy-clock-rotation.py cut.sml --mode successor-with-predecessor \
  --capture-pins pins.json --handoff-sha256 HANDOFF_SHA256 --materialize-clock clock.chk
python3 -B scripts/legacy-clock-rotation.py cut.sml --mode successor-with-predecessor \
  --capture-pins pins.json --handoff-sha256 HANDOFF_SHA256 --verify-clock clock.chk
```

Pending compaction checks require local POSIX lease support. A journal already
cleaned while the intent is still present is refused as an unverifiable
historical chain, even if the old backend can recover its own published
snapshot. The adapter verifies inputs without touching the old store, and
reuses only its displayed clock metadata, not its world, scheduler debt,
or receipt history. The receiving check verifies exact fresh bytes before
first use. No simulation starts as a side effect. Keep the separately trusted
capture pins and artifact digest; they bind bytes, not authenticity.

### Check a journal-cleared interruption using a pre-clear witness

If the historical writer has already cleared its journal but left its
intent, the original replay is no longer available from the active files.
The narrow clock check `legacy-cleared-clock.py` instead requires a separate
`successor-with-predecessor` rotation handoff produced **before** the clear,
its independently trusted SHA-256, and the independently trusted capture
pins. It requires the original advisory save-lock marker, an empty regular
journal sibling and the exact still-published successor and intent. A
missing marker, a merely empty journal, or a reconstructed/truncated prior
chain is not accepted. The standard legacy World importer remains unchanged.

```sh
python3 scripts/legacy-cleared-clock.py frozen-world.json \
  --preclear-handoff proof.bin --preclear-handoff-sha256 TRUSTED_SHA256 \
  --capture-pins trusted-pins.json
```

This checks a stopped historical cut and does not replay the cleared
journal, select data for an active backend, repair the store or migrate
World state. An optional `--materialize-fresh-clock NEW` creates the
previously checked fresh native clock in a separate path without
overwriting. Its counters start at zero; legacy tick and time are separate
metadata. The operator must trust the separately retained evidence.

For a reviewed transfer, use the same inputs with `--plan-fresh-clock`.
This prints a deterministic receipt naming the exact source, pre-clear
handoff and expected checkpoint bytes, without creating a file. Hash the
exact receipt stdout. On a separate invocation, supply that hash as
`--expect-plan-sha256` together with `--materialize-fresh-clock NEW`. A changed
receipt is refused before publication; the receipt does not reserve the
destination or certify its filesystem. The receiver can use the same
historical evidence with `--verify-fresh-clock RECEIVED` to check the exact
bytes without writes. An already advanced clock is not the fresh image.

### Examiner une reprise de trajet sans publier la simulation

Une fois une coupe native produite et vérifiée, un opérateur peut vérifier
sur une copie les frontières exactes auxquelles un résident bougerait.
Les durées d'entrée sont les millisecondes d'horloge de l'ordonnanceur
(mêmes unités qu'`advance`), pas des secondes simulées.

```sh
simumonde-historical-navigation preview-travel base avant.bin 1 25,75,100
simumonde-historical-navigation verify-travel-preview base avant.bin 1 25,75,100 apres.bin
```

La prévisualisation cite le point initial, puis chaque point de la série :
index, tick, temps simulé, dette, résident, position, destination, dernière
mise à jour, mouvement, nombre de nœuds, curseur et emplacements de route.
Le parcours reprend l'horloge, la vitesse, les horaires de déplacement et
la géométrie du fichier enregistré. Il ne crée ni sauvegarde, ni reçu, ni
commande. Le contrôle final exige les mêmes octets d'état de navigation
et d'ordonnanceur, sans comparer les reçus de commande. Il ne prouve ni
l'origine de ces commandes ni la parité générale avec l'ancien World.

The reviewed RNG overlay can also be advanced as a single immutable file with
`scripts/continue-neutral-rng-cut.py`. Each generation commits one navigation
step, one admission step, and one independently staged RNG draw. Inspect
the plan first (no operator binaries are accepted), then repeat it with the
plan pin, the three exact binaries, and a fresh destination. To advance
again, pass both the original overlay and the prior successor with their
separately obtained SHA-256 values. Up to 32 generations are supported.
The RNG member is verified against a bounded reconstruction from genesis
before each new draw. A failed stage leaves all input bytes unchanged and
does not publish even a partial successor. This is a joint publication,
not a shared simulation timestep or a full historical World restoration.

Use `scripts/receive-neutral-rng-successor.py` to open a single navigation,
admission or RNG member in its native executable. Inspection alone states
the exact bytes claimed by the received, pinned successor. Extraction
requires that inspection's pin and all three reviewed operators. The
recipient reconstructs every step from the original overlay, compares the
entire successor bit for bit and publishes only the chosen member to a new
file. This replays into temporary copies and does not advance or rewrite
the delivered source. A valid but substituted member in another lane also
blocks extraction. No integrated World, shared clock or power-loss
durability is asserted.

### Preserve an authored non-preset legacy playback rate

The standalone historical navigation projection now preserves the exact
finite binary64 playback factor in the original v3 reader's `0.25..=8`
range. It no longer rounds or refuses a valid saved factor just because
it is not a native preset. It does not clamp invalid input during
migration. Existing preset state and receipt encodings are unchanged.
Non-preset state and exact commands use distinct versioned encodings
and cannot be opened by readers that do not know those encodings.
The preset-only operator console has not changed.

The recorded rate remains exact across reopen. A guarded navigation
command bound to a different factor, even the neighbouring binary64
value, does not step the simulation or consume a key. An already committed
command is read back without a second advance. A true archived test
loads a 25-resident save after 12 steps through the historical reader
at factor 2.75 and matches two later displayed times with two native
opens. This does not imply identical resident decisions, a common
clock for independent components, or full World compatibility.

### Resume only the extracted navigation owner

A paused navigation checkpoint can be handled directly in the terminal.
The operator chooses the geometry and an explicit command key and may
check that key without resending the command:

```sh
simumonde-historical-navigation pause-receipt base navigation.seed reviewed-resume-01 resume
simumonde-historical-navigation set-paused base navigation.seed reviewed-resume-01 resume
simumonde-historical-navigation advance navigation.seed reviewed-new-step-01 100
```

The resume command consumes no elapsed time. The receipt lookup never
writes and distinguishes a match, conflict and missing/evicted key.
Replaying an old successful resume returns the earlier result, not a
second resume after a later pause. It does not unpause any other member
or edit the historical file. The reference witness checks the retained
factor 2.75, one paused and one explicitly resumed step on the original
v3 reader and on the extracted native owner.

The explicit Base home-admission profile also accepts a shared open-road cut
with both direct and routed off-duty returns. The saved Base capacity,
waiting times, route waypoints and cursor come from one clock and one archived
save. On the pinned four-resident cut, the near household's queue renews and
then drains while another resident continues along a saved road path. The
extracted native kit compares positions and goals, clock, decision and rest
state, and queue state across five independent reopen/fork steps, and checks
that the five-step fork is byte-identical. An unreviewed route, nonadjacent
edge, closed-road-plus-queue cut or unrelated domain state remains refused.
This is not a full World migration or a completed V1 criterion.

For a cut in which an active Base queue and a closed road coexist, review
with the separate `--allow-base-closed-road-admission` option. It requires
both an actual queue and a saved detour that does not cross the affected
road. It still refuses to interpret a routed or moving resident as a
stationary waiter, and it does not infer a closure or authorize changes to
the saved road state. On the pinned case, closing the road changes a route
from `3,2` to `3,8,7,2` while the near household stays queued. One clock,
road set and admission state agree through five native fork/reopen steps.
The original file remains unchanged. This option is not a full World
import or a complete authoritative migration.

### Revoir une compaction finalisée avec son ancienne lignée conservée

`review-finalized-legacy-compaction.py` accepte deux copies gelées : un
ancien checkpoint, son journal non vide et les empreintes obtenues par
audit ; puis le checkpoint compacté, son journal vide et une empreinte
indépendamment fixée. Il refuse un marqueur de compaction en attente ou
une lignée dont le rejeu ne donne pas les octets exacts du successeur.
La revue ne modifie aucun fichier et ne publie aucune sauvegarde.

La recette avec le producteur historique épinglé vérifie séparément les
deux sources. Les provenances restent distinctes, mais les deux fichiers
natifs d’admission et de navigation correspondent octet pour octet.
Cette preuve porte sur ces deux composants d’une sauvegarde Base
représentative ; elle n’établit pas la parité du World v3 complet.

Pour ajouter le contrôle RNG, produisez sur chaque source le paquet à trois
composantes avec `extend-neutral-cut-rng.py`, en gardant séparément les
empreintes de chaque paquet et de sa revue. Sauvegardez aussi la sortie de
la revue de compaction finalisée et épinglez-la indépendamment. Comparez :

```text
python3 scripts/compare-finalized-neutral-cuts.py compaction-receipt.json prior.overlay final.overlay --receipt-sha256 RECEIPT --predecessor-sha256 PRIOR --predecessor-plan-sha256 PRIOR_PLAN --successor-sha256 FINAL --successor-plan-sha256 FINAL_PLAN
```

La commande vérifie la provenance et l'égalité exacte des trois sauvegardes
(navigation, admission et RNG), pas l'égalité des deux conteneurs. Elle ne
contacte aucun moteur et ne publie ni état, ni autorisation de reprise.
Un octet différent reste refusé même si le conteneur modifié a été épinglé ;
une revue échangée entre deux sources l'est aussi. La recette séparée relit
le checkpoint compacté avec le lecteur d'origine et compare les six tirages
suivants avec Rust, après réouverture de chaque branche. Pour les deux essais,
fournissez l'archive épinglée et les binaires Linux dont les variables sont en
tête de `scripts/tests/test_finalized_legacy_compaction.py`. Pas de parité du
World complet ni de prise en charge d'une rotation encore en cours.

### Journal déjà tourné, intention encore présente

En lecture seule, `review-finalized-legacy-compaction.py --rotation-intent BASE.compact`
peut comparer la coupure « journal vidé, marqueur encore présent » à un
prédécesseur et son journal complet conservés séparément. La copie du
successeur est épinglée ; son marqueur et son journal vide doivent être les
fichiers frères exacts. La vérification prend un verrou partagé sans créer
de fichier et recalcule les trois empreintes du marqueur. L'original
v0.4.126 produit cette coupure sur un scénario Base, puis une copie est
rouverte séparément par l'original pour vérifier l'identité des octets.
Sans chaîne antérieure, avec écrivain actif, ou si un octet du marqueur ou
du successeur ne concorde pas, cette preuve n'est pas produite.

Ce diagnostic ne retire pas le marqueur et n'autorise toujours pas
l'importation native d'un état en cours de compaction. Il ne valide ni le
monde complet ni la reprise autoritaire de tous les cas de rotation.

### Recevoir un membre d'une paire neutre déjà avancée

`receive-neutral-successor-member.py` accepte la paire successeur épinglée,
la preuve du découpage d'origine, les deux empreintes d'exécutables et
l'exécutable du **seul** composant sélectionné. Il relit le compteur et
le reçu de commande dans le binaire natif, sans effectuer de nouveau pas.
Pour l'admission, il contrôle aussi la dette d'horloge rechargée sur une
copie temporaire. Une nouvelle empreinte du conteneur ne suffit pas si
sa commande annoncée ne correspond pas au reçu conservé par le composant.

`--publish` n'écrase pas une destination existante ; après perte
d'accusé, `--verify-existing` confirme les octets déjà publiés sans les
réécrire. Ce transfert ne relie pas les états vivants des deux opérateurs
et ne constitue pas une migration du monde historique complet.

Pour une sortie avancée à trois composantes, la réception optionnelle
`--native-rng-only` n'exécute que le binaire Rust neutre, sans moteurs
navigation/admission. Elle contrôle l'état et le reçu natif avant
publication, sans effectuer de tirage ni prétendre avoir rejoué la
lignée ; le mode de vérification depuis la racine reste distinct.

## Preflight selection for a pinned, bare v3 source

`python3 scripts/inspect-neutral-legacy-source.py legacy.json --require-v3-candidate SHA256`
is a read-only gate for operators deciding whether to invoke the isolated
neutral v3 reviewer. Supply the hash from your independent capture record.
Exit 0 means the same bounded input bytes match the pin and the classifier
recommends the bare v3 reviewer. Exit 2 includes older formats, unsupported
World fields, retained receipts, and interrupted saves with sidecars; the
JSON names the next check without exporting input values. For a journaled
source, keep the exact original companions and use the separately pinned
journal review; do not strip them to obtain a successful bare check.

This is not source authority, native restore, full World compatibility, or
an authorization token. The reviewer must check its own source and binary
pins again. No legacy serializer or economy engine is required to classify.

### Apply one reviewed neutral East capacity in both Rust members

A reviewed v0.4.126 East cut without a frozen legacy suspension
can be forked with a single named policy change at `market-east`.
`scripts/fork-neutral-world-capacity.py` records one exact parent, original
review, two binary digests, prior effective capacity, and new capacity.
The first invocation emits only the plan; it does not run either binary.
For example, for an existing reviewed cut with East capacity 2:

```sh
parent_cut=east.cut
args=("$parent_cut" --parent-sha256 "$cut_sha" --review-sha256 "$review_sha"
      --navigation-sha256 "$nav_sha" --admission-sha256 "$adm_sha"
      --previous-capacity 2 --capacity 0)
python3 scripts/fork-neutral-world-capacity.py "${args[@]}" > east-plan.json
plan_sha=$(sha256sum east-plan.json | cut -d' ' -f1)
python3 scripts/fork-neutral-world-capacity.py "${args[@]}" \
  --navigation-bin "$nav" --admission-bin "$adm" \
  --expect-plan-sha256 "$plan_sha" --publish east-policy.cut
```

The two native transitions are staged privately, their receipts and both
catalogues are checked, and no final file appears unless the requested
capacity agrees in both members. Neither clock advances. Other venue
capacities stay unchanged, and the original source is untouched. To
receive a member, reuse the same plan, operator pins and binaries, supply
`--successor east-policy.cut --successor-sha256 … --receive-component
navigation|admission` and name an unused output path. Both receipts are
rechecked against the saved members before the selected file is written.

This envelope is separate from the ordinary elapsed-time successor format:
each member can resume via its own native CLI after extraction. The
first version accepts only an explicit neutral capacity at the East
venue. It neither reopens a frozen historical suspension nor simulates
market activity. This is a bounded joint policy change, not the complete
World import or a claim that the two services share a running clock.

To continue directly from the edited envelope, use
`fork-neutral-world-capacity.py --advance-after-capacity` with that exact
successor and its digest, the original inputs, and a separately approved
elapsed-time plan. This verifies both existing capacity receipts, advances
each neutral member within the ordinary paired interval, and checks that
both venue catalogues still agree before emitting an ordinary successor.
This successor can be fed to the existing paired continuation command;
the preserved revision offset reflects the earlier same-clock edit.
See the [capacity-kit quickstart](native-neutral-capacity-kit.md).

### Review a pinned source before running the native tools

If you have the exact SHA-256 from the original capture but not the native
binaries, inspect the bounded navigation and admission projections:

```sh
python3 scripts/review-neutral-world-cut.py world.json \
  --source-sha256 "$SOURCE_SHA" --verify-source-only > source-review.json
```

For a frozen base plus journal use the independently obtained capture pins,
not a new hash of the materialized tip:

```sh
python3 scripts/review-neutral-world-cut.py world.json \
  --capture-pins capture.pins.json --legacy-journal world.json.journal \
  --verify-source-only > captured-source-review.json
```

Use the same explicit layout and frozen capacity options in both reviews.
For pending compaction, also supply `--legacy-compaction-intent` and, when
the new checkpoint is already published, `--legacy-compaction-predecessor`
with the actual retained predecessor. A cleared journal or missing required
predecessor still cannot stand in for the retained chain.

The bare source report stays unchanged. The retained capture report
commits to the exact replay phase, record count and independently pinned
base, journal, materialized state and applicable compaction auxiliaries,
in addition to the three projected input lengths and hashes. The tool does
not report saved values or paths. It can use the existing bounded
local journal replay checker for a pinned capture, but it does not run
either receiving native engine, rewrite the capture, or publish a checkpoint.

Pass the SHA-256 of the applicable report as
`--expect-source-review-sha256` in the subsequent native review. A bare
copy with identical materialized bytes and identical projections will
not authorize that review for a different lineage. A mismatch fails
before either native engine is invoked. This does not replace the separate
native review hash required for publication, authenticate a source, or
restore the full historical World.

At receipt time, use `--expect-capture-pins capture.pins.json` with
`receive-neutral-world-cut.py` for a bundle produced from a retained journal
or compaction. Keep this reference separately from the received cut.
The receiver compares the entire capture commitment before it runs a
native reviewer or publishes a selected member. It does this for both
`--verify-both` and `--component`. A successful receipt adds
`capture_pins_matched: true`; without the option, existing receipt formats
are unchanged. This check compares independently retained commitments;
it does not replay the archived journal again or authenticate the source.
It will not treat an imported bare checkpoint as verified journal lineage.

Historical case 52: the pinned archive produces the clean v3 sample.
The archived reader and the neutral importer refuse a shortened health
column and a social number decoded as non-finite. The native neutral
control can be reopened in a separate run; the invalid cases cannot
publish or replace a cut. This does not certify full World restoration.

### Neutral native checkpoint journal verification

`simumonde-scenario verify-journal <initial-checkpoint> <workload-file> <published-checkpoint>`
checks a stopped publication without updating it. Supply the original empty-journal
native checkpoint and the independent ordered list of receipt keys and elapsed
milliseconds (the workload format, at most 32 unique intervals, including any
zero-duration commands). The verifier reconstructs privately, checks every ordered
receipt including event records, and compares the full serialized scenario state.
This does not establish provenance or historical World recovery, resume a live
writer, or replace preserving the independent journal.

Case 151 is partial: the archived 40-resident case creates its original
destination and performs the original delivery before the save. After
migration the native route, cursor, destination and clock match the archived
reader. A fresh source review for a different payroll value yields identical
native bytes, whereas reusing the old review or supplying a route count of
13 refuses. This demonstrates the neutral projection and its exclusions,
not wage, delivery-ledger or complete World persistence.

For a retained checkpoint pair, `verify-journal-prefix` takes the same
independent initial state and journal plus the older and current checkpoint
paths, followed by the independently retained number of consumed commands.
It checks both exact boundaries and reports remaining commands. A saved
frontier at the same tick but with fewer commands cannot substitute for
the recipient’s own recorded cursor.
A zero-duration committed command still counts. Identical ticks and
registers do not excuse a different command key or ordering. This is a
read-only check of stopped native checkpoints, bounded by the workload
format. It does not open or recover a legacy World.

Case 152 is partial. Using the original 25-resident example, the pinned
v2 save without the four newer columns and the archived reader's upgraded
v3 save produce byte-identical neutral checkpoints with all route defaults.
The original corrupt route count (13) is refused without replacing a valid
checkpoint. A v2 save with just one newer route column is explicitly outside
the native migration profile. This is not a claim about full allocation,
complete World recovery, or wage defaults in the neutral engine.

`resume-journal-prefix` takes the same arguments and performs the same
two exact checks, then returns only the later results with their original
command keys. It includes commands that emitted no events. It delivers
nothing before verification succeeds and does not advance, acknowledge or
write any saved state. A consumer saves its new command cursor separately
after handling the returned results.

### Parité géométrique des fermetures (cas 235, 237 et 238)

Dans le ZIP historique v0.4.126 épinglé, lancer sous Node 24, depuis sa racine :

```sh
node --test --test-name-pattern='fermeture ciblée|trajet direct en cours|barrière géométrique' tests/road-closure.test.mjs
```

Dans la racine Rust, exécuter :

```sh
cargo test --locked -p simumonde-agents --features navigation --lib mobility::replan::
cargo test --locked -p simumonde-agents --features navigation --test reference_road
```

Les preuves reprennent les deux trajets simultanés (un seul recalcul, y compris à
la réouverture), la transition de trajet direct à inaccessible, et les six
prédicats de barrière, y compris le contact et l’évacuation directionnelle.
Elles n’établissent ni la parité HTTP des fermetures (234), ni la reprise
planifiée complète (236, 239), ni la fermeture de M07-01.

### Destination bornée et détour conservé (cas 242 et 241)

Le point d’entrée historique explicite `MobilityWorld::set_legacy_clamped_goal`
borne une destination finie et mesure la route vers les mêmes coordonnées
arrondies que celles qui sont enregistrées. Les entrées non finies sont
refusées, et `set_goal` reste strict. Pour la position [2390, 690] et la
destination demandée [2500, 690], le but enregistré est [2400, 690] et la
distance vaut exactement 10 (cas 242).

Le cas 241 est partiel : le détour natif contourne le carrefour 1 via les
nœuds actifs [6, 7, 8], à la même distance que dans le ZIP v0.4.126. Le
checkpoint natif préserve la ligne de navigation et les fermetures, pas
l’intégralité des tableaux du World JavaScript. Le recalcul après reprise
n’avance pas l’horloge et ne réécrit pas le checkpoint.

```sh
cargo test --locked -p simumonde-agents --features navigation --test reference_road archived_24
```

### Destination bloquée puis réouverture de la route (cas 239)

Sur le véritable fichier v3 créé par le test archivé, la destination
à l'intérieur de la liaison fermée reste inatteignable après reprise.
La réouverture du même segment dans un nouveau processus Rust rend
exactement la route observée dans l’archive, sans déplacer le résident ni
avancer le temps. Un horizon erroné refuse l'édition sans écrire.
Rejouer la même clé relit l'accusé natif sans écrire une seconde fois.
Ceci vérifie les assertions de route du cas 239, pas un pas de mouvement
en reprise ni l'état complet du World.

For a snapshot detached by the frozen checkpoint exporter, keep the capture
pins independently of the export plan. Pass `--expect-capture-pins` to
`review-frozen-neutral-cut.py` along with the approved export plan digest.
The check compares the original base and journal commitments before native
review, even when two export plans describe the same snapshot bytes. The
detached reviewer does not replay the deleted journal; the resulting native
bundle still describes a verified bare snapshot, not a replayed journal.

### Review an interrupted export without publishing anything

On Linux, an operator can use an independently retained pin document to
review an interrupted historical compaction under its original lock:

```sh
python3 scripts/export-frozen-legacy-checkpoint.py base.json \
  --journal base.json.journal --capture-pins trusted-pins.json \
  --compaction-intent base.json.compact
```

If the successor checkpoint was already published, also supply
`--predecessor retained-before-compaction.json`. The complete original
journal is mandatory in both states. The latter path independently
reconstructs the successor and requires byte equality with the published
checkpoint. A cleared/truncated journal, missing predecessor, stale pin or
active writer is not repaired or bypassed.

The report confirms a historical materialization digest only and indicates
`published: false`. These modes refuse a destination, even with a reviewed
plan digest. The native neutral reviewer still accepts only its finalized-pair
export contract. Do not copy the report into that workflow or strip companions
to get around this boundary. The original source family is not modified.
