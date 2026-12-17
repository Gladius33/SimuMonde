# Historical interface catalog (M01-03)

This is the decision catalog for the bounded authority surface of the private
v0.4.126 release. It complements the 320-test and 24-browser-case inventories.
It is not a test of native acceptance or a claim that the M01-03 gate is closed.

```sh
python3 scripts/verify-legacy-interface-catalog.py /path/to/SimuMonde-v0.4.126.zip
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
  python3 -m unittest discover -s scripts/tests -p test_verify_legacy_interface_catalog.py
```

Use Node.js 24 and Python 3, with local loopback. The verifier hashes bounded
archive bytes **before** invoking Node or extracting flat `src/` and `outils/`
modules. It runs only the pinned archive in an isolated temporary directory on
an ephemeral loopback port, ticks disabled, four synthetic agents and one
locally generated test save. It prints only counts on success and exact
missing/extra inventory identifiers on drift. It never needs a real user save
or copies historical source, save values, tokens or HTTP bodies into the repo.
Do not place the reference ZIP in Git.

## Audit des 320 cas de référence

Le registre d’essais historiques reste distinct du compteur V1 et du
nombre d’itérations. Pour le relire sur un commit exact :

```sh
python3 scripts/audit-reference-inventory.py --revision "$(git rev-parse HEAD)"
# Une autre révision exacte peut être donnée avec --baseline pour voir les changements de statut.
```

Le contrôle lit uniquement les objets Git, pas les fichiers de travail.
Il exige les 320 identifiants, un statut explicite par cas, et pour chaque
cas déjà marqué vérifié au moins un test local nommé dans les sources
commitées. Une note seule, un test disparu ou un chemin redirigé ne suffit
pas. Le JSON affiche séparément les cas vérifiés, partiels et non instruits,
et l’empreinte de l’inventaire. Ce contrôle n’exécute pas les tests
référencés, ne modifie aucun statut et ne qualifie ni M07-01 ni la V1.

## Observations

- Compare the separate [HTTP contract matrix](legacy-http-contracts.tsv)
  with all 17 live route envelopes and all 22 schema/dispatch commands.
  Each entry fixes its native disposition, query or consumed request members,
  success envelope, and what was exercised. The bounded sample covers 15
  safe reads, four known invalid read parameters, both POST paths'
  missing-token rejection, a full render frame followed by a matching
  revision delta, and authenticated synthetic pause, speed, road, observer, weather and admission capacity controls.
- The root member names and JSON types are checked exactly in these samples.
  Selected nested maps and array row shapes also have checks; `empty` means
  the test observed no rows, not that populated rows are supported or tested.
  The command catalog checks dispatch member names against the archived
  source and the 9-command receipt subset against live `GET /api/v1/schema`.
  `command-result` is the unexercised handler result slot, not a result type
  guarantee. This *collector* dispatches no other command and replays no
  receipt. Its schema-only evidence labels are not a claim that the
  separately scoped archive tests below never exercised those operations.
- The response bodies, sample values, error text and generated token are not
  serialized to the catalog or printed by verification. Verification prints
  only aggregate results or category/name drift.
- Enumerate the live v3 World envelope (61 fields, including optional East
  account), its 25 array names and the backend-only receipt field; separately
  inventory the first journal entry and its delta envelope. No nested shape
  coverage beyond these named levels is implied.
- Every observed row in [the TSV](legacy-interface-catalog.tsv) has an explicit
  migration disposition. `projected` means a bounded Rust pipeline reads that
  field along at least one supported path, not that every value or behavior is
  implemented; `different` means a narrowed/replaced contract; `unsupported`
  means no compatibility is promised by this adapter.

The archived observer clamps a finite coordinate outside the map, but an
invalid coordinate type returns HTTP 200 without moving the observer. The
archived weather command likewise applies a known label but silently ignores
an unknown one while returning HTTP 200. Neither observed no-op is a native
contract. Use the native bounded observer and descriptive weather contracts,
not an adapter that equates the archived success envelope with a state change.
The catalog evidence samples the isolated archived backend, not weather effects.
To change descriptive weather on an already imported navigation checkpoint,
use the native command:

```sh
simumonde-historical-navigation weather base world.bin weather-rain-001 pluie
```

Choose the known geometry (`base` or `east`) and a unique receipt key.
Only `clair`, `nuageux` and `pluie` are accepted. A successful reply reports
the weather recorded by that key and the current weather separately; replaying
an old key after a more recent change returns the old result without undoing
the newer value. An unknown label or key reuse with another value is refused.
This command changes a descriptive label, not the clock, routes, or economy.
The archived World file is not modified and the legacy HTTP contract is not
served by the command.

For `buildingCapacity`, the archived backend applies a positive clinic
override, then removes it when the value is explicitly `null`. Omitting the
value, supplying a negative number, or naming an unknown place returns
HTTP 400 without mutating state. The private-reference test imports both
v3 snapshots and compares occupancy, effective capacity and overflow to the
separate native admissions report. A typed native reset restores the default;
replaying that reset after a newer edit does not overwrite the newer value.
This is admission-only evidence. It does not cover the historical operation's
workplace closure effects when the limit is zero, or HTTP wire compatibility.

The private-reference navigation suite verifies this using an archived v3
save emitted after a real tick. It checks native reopen, the descriptive
label, positions, receipt conflict, exact bytes after retry, and no archived
source write.

## File and protocol decisions

The [format decisions](legacy-format-decisions.tsv) match each of the 18
independently observed [format profiles](legacy-format-shapes.tsv) exactly
once. These profiles are observations, not 18 distinct file formats. Five
are conditional candidates for a named Rust receiving boundary; seven are
evidence only in verified lineage; three are archived observations only; and
three are shape observations, not receiving formats. The verifier rejects a
missing, extra, duplicate or structurally contradictory decision. It does
not verify the behavior stated by a decision or approve a V1 scope change.
Browser storage, HTTP and coordination-file decisions remain separate below.

| Historical surface | Migration disposition |
|---|---|
| Standalone `World.serialize()` JSON v3 | Explicit bounded projections only. Use the [compatibility check](legacy-v3-compatibility.md) against the receiving layout. Treat other state as unmigrated. Neither re-export nor historical file equivalence is promised. |
| Backend base checkpoint JSON v3 | Same World field inventory plus `commandReceipts`. Backend receipt history is not migrated. Resolving a snapshot and reconciling outstanding commands is separate from checking a JSON projection. |
| v1 / v2 World JSON read branches | The archived deserializer successfully reads bounded synthetic v1 and v2 envelopes in the separate classification audit. Use the [stationary base navigation check](#reprendre-une-coupe-de-navigation-immobile-v1-ou-v2) or an explicitly selected [bounded v2 movement profile](#reprendre-un-déplacement-explicite-du-lecteur-v2); no full-world compatibility promise. |
| `.journal` JSON-lines delta chain | Not a standalone native import. An old base alone may omit still-authoritative deltas. Explicit [bounded pair replay](legacy-v3-compatibility.md#historical-base-plus-journal) can verify an uncompacted frozen v3 base and journal before the typed Central projection; do not treat records alone as a save. |
| `.compact` compaction intent and save lock / temporary sidecars | Old recovery and coordination artifacts, not saves. Do not feed them to a native importer; no crash-recovery or compaction compatibility promise. The separate classification audit provokes real intent-synced and checkpoint-synced interruptions; phase observations are not repairs. |
| HTTP v1 and its browser/module consumers | The native HTTP, rendering, command and receipt contracts are separate. Do not connect a historical client or serve a historical mod by assuming endpoints, payloads, and semantics match. Browser flow evidence lives in the [browser case map](historical-browser-case-map.md). |

The remaining checks include response and request schema mapping per endpoint,
nested JSON-state representations and unexercised historical modes/recovery
cases. No permission to drop a historical requirement is inferred from a TSV
status; an explicitly approved scope change belongs in the V1 acceptance
record, not in this verifier.

## Read-only classification and observed recovery surface

```sh
python3 scripts/import-legacy-economy.py state.json --classify-legacy-source
python3 scripts/import-legacy-economy.py exported-slot-value.json \
  --classify-legacy-source --browser-slot-value
```

This classification does not require the Rust engine or Node, cannot read a
live browser store, and does not execute a selected file, run journal replay,
or publish anything. It reports no saved values, paths or hashes. Exit 0 means
**candidate for typed checking**, not compatible, current or authenticated.
Other dispositions exit 2. A raw browser value and a standalone World JSON
can have the same envelope; the browser flag records the caller's declaration
rather than inferring a source.

| Surface | Evidence and classifier disposition |
|---|---|
| World v1 JSON | Archived `World.deserialize` with bounded v1 example without social/route columns reconstructs both decision/update clocks from saved time; missing classic column failed. Stationary examples without sidecars return `candidate_stationary_navigation_check`; other early inputs remain `archived_reader_only`. The test establishes the v0.4.126 reader branch, not original v1 writer provenance. |
| World v2 JSON | Same actual reader, with social columns retained and no route arrays; stored home coordinate restored and route count defaults to zero. Missing employer column failed. Exact-source candidates include the stationary and explicitly selected moving profiles below; other shapes remain `archived_reader_only`. This does not certify a historical v2 writer or a full Rust migration. |
| World v3 JSON | Actual serializer produces bounded known column envelope. A bare source without observed sidecars is a candidate for typed validation only; the classifier does not prove a detached copy is current. |
| Browser `simumonde-save-v1` | Actual archived Chromium Save stores v3 World JSON in a clean localStorage slot under this key, then Load restores its six-resident world after a reset to four. The key is **not** payload version 1. An outer exported key/value wrapper is not World JSON; extract only the raw selected slot value outside this tool. |
| Backend base v3 JSON | The authoritative backend adds `commandReceipts` to World v3. Classifier recognizes bounded receipts without displaying them; native seeding refuses a nonempty or malformed receipt history and never migrates it. |
| Legacy `.journal` | The archived writer emitted ordered sparse/full records in the separate pair-replay test. Standalone classification checks bounded record shape, consecutive sequence and adjacent links only. It reports empty, starts-at-one, or retained suffix, not a verified hash, base, published checkpoint, or authoritative lineage. A known v3 base with this sibling requires explicit verified replay. |
| `.compact` before or after checkpoint publication | Genuine archived interruptions just after intent sync and checkpoint sync produced a frozen pending intent. The classifier reports raw base bytes matching the intent's `previous` or `next` digest and whether the raw journal matches; these are observations, not a choice between versions or permission to repair. Noncanonical or mismatched bytes can be unknown. Default import refuses all pending intents. Explicit typed migration can materialize the [still-published predecessor](legacy-v3-compatibility.md#explicit-pending-compaction-predecessor-proof), or verify the [published successor if the exact old base was retained](legacy-v3-compatibility.md#published-successor-with-a-retained-predecessor-copy). Both need the complete original journal and lease, and neither repairs the old store. |
| `.lock` and `.new-&lt;pid&gt;` | Separate coordination/staging names, never candidate saves. Identifying a lock file alone does not establish an active writer. Classification of an associated base uses the existing nonblocking shared lock check where supported. No orphans are promoted. |
| Native command envelope | Native v1/v2 magic is a routing hint only. The owning native command must verify its checksum/payload; the historical classifier does not. |

### Neutral projection boundary

An independent check against the pinned archive also covers the East cut
from an actual v3 journal delta, and from two interrupted compaction phases
with the complete retained lineage. The earlier checkpoint predates a road
closure and an East admission queue. On a new process the native navigation
owner reports the saved closure and wait, the admission owner reports the
new East capacity, and the scenario owner produces the next archived RNG
draw. A published checkpoint without its required predecessor is refused
without creating the destination, an already-cleared journal is not promoted,
and the historical capture is not repaired. Before publishing, both native
seeds must reopen at the exact reviewed input instant; the individual receiver
checks its own seed against the same binary64 instant and refuses a mismatched
time even when both copy digests match. This compares the initial cut only:
no economic balances, shared live clock, world or full migration are claimed.

Reproduce with Node.js 24 and the three isolated Linux native binaries using
`scripts/tests/test_neutral_journal_cut.py` (its environment variables are
listed at the top of the test). Do not commit the reference archive.

For an otherwise shape-valid bare v3 source, `neutral_projection_blockers`
may list fixed labels for a declared historical mod or a retained nondefault
domain effect. This is diagnostic only: a v3 source can remain a candidate
for a scoped typed import without being a candidate for neutral continuation.
The navigation and both admission projections independently refuse these
inputs after verifying their source bytes, including older scalar-only
saves. The diagnostic never exposes mod names or values and does not
evaluate a manifest. This is not a port of the historical mod contract,
nor proof of full World equivalence for vanilla saves.

The pinned neutral admission handoff also accepts `--preflight` in place
of a destination. With the same explicit venue selection and independent
source and receiver pins as a real seed, it validates the typed candidate
and reopens its checkpoint payload in memory. It returns counts, payload
length, and the projection and binary digests; it creates no checkpoint and
does not check or reserve any destination. This mode does not accept a clock
TTL or claim the map's clock is recoverable.

For an unclocked admission cut, save the exact preflight stdout, review
its scope and bound projection and receiver digests, then pass the SHA-256
of that report with `--expect-plan-sha256` on the separate publication
command. The owner rebuilds the plan using the same pinned native runner
that would create the checkpoint. A changed projection is refused before
staging even if the caller now supplies a valid pin for the changed source.
The same reviewed report can describe equivalent verified projections, not
prove byte identity of their unselected historical state. This check is not
a signature, and does not support a clocked seed or overwrite a destination.

For the explicitly clocked form, choose both venues with
`--clock-preflight --clock-ttl SECONDS` instead of a destination. The
pinned native owner validates and reopens the initial phase payload without
creating a checkpoint or advancing time. Integral origins use the original
format; bounded fractional origins keep the original binary64 bits.
To bind a subsequent clocked publication to that exact plan, pass the
report SHA-256 as `--expect-clock-plan-sha256` with the same TTL and
projection. The separate `--expect-plan-sha256` still binds only unclocked
seeds. The plan does not certify writable storage or future advances.

### Read-only neutral aliases

The native map owner accepts `catalogue-named CHECKPOINT` or
`clock-catalogue-named CHECKPOINT` with a bounded ASCII alias manifest on
stdin. The first line is `SM-NEUTRAL-PLACE-ALIASES-V1`. The remaining
tab-separated rows are `alias ID LABEL X Y WIDTH HEIGHT DEFAULT_LIMIT`,
in complete position-ID order. The labels must be distinct lowercase
ASCII labels, and all four geometry values and the default limits must
match the same committed checkpoint. Current limits are read from that
checkpoint, not the alias file, and can change between invocations. The
clocked output also identifies the committed revision.

The manifest is supplied by the caller, not written to the checkpoint or
used as authoritative state. An invalid or partial manifest produces no
catalogue. Only numeric identities, aliases, rectangle geometry and
limits are exposed; resident and queue data are not included. This is
not the historical HTTP registry or a claim of full parity.

Archive v0.4.126 case 211 has partial evidence against the actual pinned
archive: its JavaScript catalogue survives restore, and a neutral native
projection of the same serialized case preserves the market and clinic
rectangles and capacities, including the closed market's zero capacity.
Two fresh catalogue processes leave the source and native checkpoint
unchanged. The later explicit full-layout comparison checks all six original
identifiers, kinds, rectangles and active limits including the unmetered
park, independently of display labels and order. The native package does
not restore the historical HTTP endpoint or the complete original world;
case 211 remains partial.

Case 210 is partial: the original Node test and the native test
`registry_composes_two_neutral_providers_without_overrides_or_source_changes`
cover multiple same-kind declarations, invalid bounds and duplicate IDs.
The independent extracted package recombines alternating declarations from
the six-place archive into the same immutable output in either order,
without changing source files or overwriting a registry. This does not port
the JavaScript array/object API or its precise mutation and error semantics.
Case 212 is partial. In the actual pinned archive, Node 24 returned the
catalogue after closing the clinic. On the exact Linux package checked in
[PR #685](https://github.com/Gladius33/SimuMonde/pull/685), six projected neutral
places matched that response, including coordinates and zero versus absent
capacity. The native immutable backup serves the identical JSON over CLI and
read-only loopback HTTP; repeating GET did not modify the source or backup.
Write methods and unknown paths are not accepted. The package does not query
a live simulation or reproduce legacy display labels. Live authoritative
catalogue and full historical HTTP parity remain open.

### Separate source and command proofs

- The archive tests observe both compaction sides and a real
  `journal-cleared` boundary. The
  [predecessor/cleaned-journal tests](../scripts/tests/test_import_legacy_compaction_predecessor.py)
  refuse to reconstruct an absent predecessor chain after cleanup, even
  with a supplied predecessor copy. This does not select a startup state
  or repair the archived directory.
- The [frozen journal audit](legacy-v3-compatibility.md#audit-a-frozen-historical-journal-without-importing-state)
  compares exact retained replay bytes in memory, including at a real
  `journal-synced` interruption of a supported v3 fixture. Explicit pins
  can bind the later scoped native preflight and seed. Neither replay nor
  matching pins proves authenticity, general v1/v2 import, full World
  compatibility, or automatic power-loss recovery. The
  [clock inspector](../scripts/inspect-legacy-world-clock.py) reports only
  clock metadata after verification of the known archived shape.
- The [retained-hand-off test](../scripts/tests/test_import_legacy_receipt_handoff.py)
  separately exercises the archived `settleClosedPayroll` fixture and its
  same-process replay, then proves a retained receipt makes native handoff
  refuse. A [distinct process restart test](../scripts/tests/test_legacy_receipt_http_catalog.py)
  verifies the exact HTTP success response after restart, and a 409
  response when a genuinely different valid argument is submitted with
  the same key. The replay and conflict do not change state or the frozen
  store. The check is historical, not an economic rule change or proof
  of native HTTP compatibility.
- The [archived render resynchronization test](../scripts/tests/test_legacy_render_resync_catalog.py)
  exercises a nonempty sparse update, retains a known base until the
  window edge, then verifies complete-frame fallback after eviction
  and another sparse update from the recovered frame. It checks the
  backend/decoder contract independently of a screen, not native or
  browser parity.

The authenticated speed probe exercises both limits and a fractional rate,
then rejects out-of-range and nonnumeric values without changing saved bytes.
Closing one road returns true; repeating the same closure with the opposite
orientation returns false without creating a second causal event. Invalid
roads or nonboolean flags leave state unchanged. These controls are not
durable on their own: a separate explicit save writes the next delta and a
fresh archived backend opening copies of the exact base and journal restores
the same serialized state. No archived HTTP contract is enabled in Rust.

The archive catalog and these audits cover the listed envelope branches
and the bounded HTTP samples described above.
**M01-03 remains open:** unexercised command effects and exact result variants,
receipt retry/conflict/failure behavior, populated sample arrays and deeper
schema/option combinations, render history eviction and resynchronization
variants, remaining historical recovery phases, and reviewed native parity
or approved differences are not covered. The HTTP result is historical
evidence only; the Rust product does not accept these wire contracts.

The separate audit can be reproduced with Node.js 24 and a pinned private
archive outside Git. Set a sandboxed Chromium executable for the actual
browser test:

```sh
SIMUMONDE_REFERENCE_ZIP=/path/to/SimuMonde-v0.4.126.zip \
SIMUMONDE_REFERENCE_BROWSER=/path/to/chromium \
  python3 -m unittest discover -s scripts/tests -p test_classify_legacy_source.py
```

### Vérifier une publication initiale de navigation

Si l'accusé de publication manque, `migrate-pinned-legacy-navigation.py` accepte
`--verify-existing CHEMIN` avec les mêmes pins de source et de binaire que le
mode de publication Linux. `--expect-plan-sha256` est également utilisable.
Le binaire reconstruit en mémoire le checkpoint initial V2 et compare tous
ses octets, y compris les reçus natifs vides. Un fichier avancé ou doté d'un
nouveau reçu ne correspond plus, même si sa géométrie n'a pas changé. Le
contrôle ne réécrit pas le fichier et ne publie pas une cible absente.

Le cas historique 25 est rejoué séparément : le backend v3 sauvegarde puis
rouvre son monde de 20 résidents après 100 pas. Seule sa coupe de navigation
est transformée et vérifiée côté Rust, puis avancée d'un pas dans un nouveau
processus. Cela ne reprend ni le monde v3 complet, ni les comportements ou
la comptabilité ; le résultat est une couverture partielle.

### Diagnostics d'admission à plusieurs seuils

`simumonde-historical-navigation admission-report-batch base|east CHECKPOINT`
lit jusqu'à 16 seuils en secondes, un par ligne sur l'entrée standard. Tous
sont évalués sur le même état Rust arrêté, dans l'ordre demandé. Un seuil
invalide refuse tout le rapport ; rien n'est écrit dans la sauvegarde et
aucune attente n'expire lors de cette lecture. Un arrivant dont l'attente
égale le seuil compte comme en retard.

Le test de référence compare la réponse historique du cas 28 et un scénario
avec deux demandes en attente aux lignes produites par le Rust natif. La
correspondance des résultats ne porte pas sur le transport HTTP ou sa
compatibilité avec un client historique.

## Consulter la fenêtre causale d'une sauvegarde v3 figée

```sh
python3 scripts/review-legacy-causal-window.py current.json --source-sha256 CURRENT_PIN
python3 scripts/review-legacy-causal-window.py current.json --source-sha256 CURRENT_PIN \
  --previous previous.json --previous-sha256 PREVIOUS_PIN --after LAST_CONSUMED_ID
```

Le diagnostic porte sur les observations, pas sur l'état du moteur. Il vérifie
la fenêtre de 128 lignes du format v0.4.126 et distingue un parent absent, encore
visible ou sorti de la fenêtre. Une sauvegarde ancienne sans aucun des trois
champs causaux n'a pas d'historique disponible. Une présence partielle, un
parent futur, un saut d'identifiant ou un type de ligne inconnu sont refusés.

La comparaison exige deux captures indépendamment épinglées que l'opérateur
identifie comme appartenant à la même simulation. Elle compare toutes les
observations conservées en commun, y compris les lignes déjà consommées,
et n'émet que les lignes postérieures au curseur. L'absence de recouvrement,
un trou avant le curseur ou une modification dans le recouvrement bloquent
la reprise. La concordance ne prouve pas une parenté au-delà du recouvrement.
Aucune ligne n'est importée dans un checkpoint et aucun événement, prix,
transport ou effet de domaine n'est rejoué. Les captures n'ont pas de journal
adjacent non résolu. Cela ne porte pas la causalité du World v3.

### Reprendre une coupe de navigation immobile v1 ou v2

Une coupe optionnelle est disponible pour une sauvegarde World **nue** v1
ou v2 de la géométrie de base, sans journal, compaction, reçus historiques
ni trajet à reprendre. Indiquer `--early-route-free-version 1` ou `2`
et utiliser `--preflight-exact-source` avec les empreintes indépendantes
de la source et du binaire Linux. Le plan annonce la version ancienne et
lie les octets originaux. Seul ce plan, fourni en SHA-256 avec
`--expect-source-plan-sha256`, permet `--publish` ou `--verify-existing`.
Le mode v3 par défaut est inchangé.

La position et la destination doivent être identiques pour chaque résident,
avec état immobile. Le lecteur de l'archive v0.4.126 initialise les routes
absentes à vide et, en v1 seulement, la dernière mise à jour à l'heure
de la sauvegarde. Les deux exemples créés puis relus par ce lecteur
produisent les mêmes octets Rust que sa réexportation en v3. Cela ne
certifie pas d'anciens producteurs v1/v2, ni la reprise d'un trajet en cours,
de la comptabilité ou du World complet. Une source modifiée n'est pas
acceptée sous un ancien plan, même si les coordonnées sont identiques.

Pour toutes les coupes v1/v2, les champs de premier niveau doivent appartenir
au catalogue borné du lecteur v0.4.126. Un nouveau champ n'est pas assimilé à
un état absent, même si les octets ont été épinglés par empreinte. Le tri
reporte un motif fixe sans révéler le nom ni la valeur ; le préflight ne
produit pas de plan et ne modifie aucun fichier. Les coupes saines relues par
le lecteur archivé restent comparées aux octets natifs de leur réexport v3.
Cette règle ne transforme pas le catalogue en promesse de reprise complète.

### Reprendre un déplacement explicite du lecteur v2

Pour le seul format v2, `--early-v2-reader-motion` choisit séparément
la projection du mouvement explicite du lecteur v0.4.126. La position,
la destination, le marqueur de mouvement et la dernière mise à jour sont
conservés. Un résident doit être immobile sur sa destination ou déclaré
en mouvement vers une destination distincte. La topologie de base doit
être intacte, sans route fermée, capacité dérogatoire ni file d'admission.
Le format v2 ne contient aucun itinéraire : le lecteur initialise les
points de route à vide, et le Rust ne prétend pas retrouver un trajet perdu.

Le précontrôle et la vérification exigent les mêmes empreintes séparément
approuvées que la coupe immobile ; le plan identifie explicitement le mode
de mouvement. Un cas relu par v0.4.126 et réexporté en v3 donne le même
checkpoint initial et le même pas Rust après reprise, avec départ du
résident vers sa destination. Ni l'équivalence de la trajectoire à
l'ancien moteur, ni la migration d'une sauvegarde v1 mobile ne sont promises.

### Reprendre une coupe v2 mobile avec routes fermées

`--early-v2-reader-road-cut` est une option séparée : gardez le profil de
géométrie de base, une source v2 nue et épinglée, un mouvement explicite,
et au moins une fermeture issue des routes connues. Les files d'admission,
capacités dérogatoires et itinéraires ambigus restent exclus. Ce mode
préserve les fermetures ; il ne reconstitue pas les itinéraires absents
des colonnes v2.

Utilisez d'abord `--preflight-exact-source` avec l'option ci-dessus et
le binaire natif épinglé. Le plan distingue cette coupe et lie les octets
de la source. Publiez sous un nouveau nom, ou vérifiez un checkpoint
existant avec `--verify-existing`, en gardant cette même option et en
fournissant l'empreinte approuvée avec `--expect-source-plan-sha256`.
Le mode de mouvement à topologie intacte ne prend pas implicitement
en charge une fermeture. Aucun format ancien complet n'est qualifié.

### Reprendre une coupe v2 mobile avec routes fermées et admission

`--early-v2-reader-road-admission-cut` est une option séparée pour une
source nue de base v2, épinglée et revue avec `--preflight-exact-source`.
La coupe contient du mouvement explicite, une fermeture connue, une
capacité dérogatoire et une file d'entrée non vide. Le noyau vérifie les
lieux, seuils et résidents des files ; il conserve leur ordre et les
instants de premier et dernier contact. La file de service active et les
champs inconnus sont refusés. Aucun itinéraire absent de v2 n'est inventé.

La publication exige l'empreinte du plan de cette option, et la consultation
`--verify-existing` ne rejoue aucun pas. Une coupe construite pour le
lecteur v2 de l'archive v0.4.126 est réellement relue par ce lecteur, puis
réexportée en v3. Les deux imports produisent le même checkpoint natif,
puis les mêmes octets après un pas dans de nouveaux processus. Le chemin
v2 sans file refuse toujours cette source. Ce test n'établit ni la
provenance d'un ancien producteur v2 ni la parité complète du World.

### Prévoir une continuation sans publier de sauvegarde

Après `--preflight-exact-source`, repassez le SHA-256 du résultat à
`--expect-source-plan-sha256`, avec les mêmes pins de source et de binaire.
`--preview-travel --resident-id 1 --elapsed-ms 25,975` rend les observations
natives sans créer de sauvegarde ; `--review-travel` rend un document qui lie
la trace et toute la séquence à la source déjà approuvée. Pour vérifier une
sauvegarde effectivement avancée par ailleurs, ajoutez `--verify-travel FILE`
et `--expect-travel-review-sha256` avec le SHA-256 du document de revue.
L'état natif entier est comparé en lecture seule, hors reçus de commande.
Une même durée découpée différemment n'est pas la même revue. Les sorties ne
prouvent pas la reprise intégrale du moteur historique.

### Contrats de forme enregistrés séparément

La [matrice de formes](legacy-format-shapes.tsv) vérifie les noms et types
du World v3 nu, de sa variante régionale et du checkpoint du serveur. Elle
vérifie la largeur relative des 25 colonnes avec deux populations distinctes
et la forme réellement émise pour l'entrée de journal de pause. La sonde
n'exporte aucune valeur de sauvegarde. Avec `--observe-format-shapes`, son
résultat inclut les formes vérifiées. Toute différence signale le profil
concerné sans produire de rapport de succès. Les décisions de portage
restent dans le catalogue et la matrice HTTP ; un type observé n’établit
ni la sémantique interne, ni la prise en charge d’un autre scénario.

Les profils `reader-v1-*` et `reader-v2-*` décrivent seulement des coupes
construites puis réellement relues par v0.4.126. Le v1 reconstruit deux
horloges lues ; le v2 conserve ses colonnes sociales et ne retrouve
pas un trajet v3 absent du fichier. Ce n'est pas une preuve de provenance
d'anciens producteurs. Pour le journal, le collecteur fait émettre deux
variantes natives à l'ancien serveur, une paire clairsemée et un tableau
remplacé en entier, avec contrôle d'ordre et de liens adjacents. La vérification
affiche les noms et types, jamais les valeurs ou les empreintes des entrées.
Le collecteur ne rejoue pas le journal et n'établit pas l'autorité d'un
checkpoint.

Pour la compaction, la sonde arrête le producteur archivé dans trois phases
sur des jeux synthétiques : intention publiée avant remplacement, nouveau
checkpoint publié avec l'ancien journal, puis journal vidé alors que
l'intention existe toujours. Elle vérifie les relations des octets observés
sans publier leurs empreintes. L'ancien lecteur doit reconstruire le même
état en rouvrant trois copies temporaires, et refuser le journal modifié.
Les fichiers témoins ne sont pas réparés. Ce résultat porte uniquement sur
la reprise de l'ancien lecteur, pas sur l'autorité d'une capture reçue ni
sur la reprise Rust.

### Une source, deux continuations indépendantes

`scripts/review-neutral-world-cut.py` accepte un fichier v3 nu explicitement
épinglé, les binaires Linux de navigation et d'admission et leurs deux
empreintes, et un TTL. Les deux vérifications typées partent des mêmes
octets gelés et doivent retrouver la même population. Le fichier
historique ni ses données économiques ne sont inclus dans la remise.

Après revue, passer `--expect-review-sha256` avec l'empreinte du
rapport, et `--publish NOUVEAU` pour écrire un seul conteneur immuable.
Pour contrôler **les deux** moteurs du destinataire sans rien publier,
ajoutez `--verify-both` avec les deux binaires et leurs empreintes :

```sh
python3 scripts/receive-neutral-world-cut.py COUPE.cut \
  --bundle-sha256 SHA_COUPE --expect-review-sha256 SHA_REVUE --verify-both \
  --navigation-bin NAV --navigation-sha256 SHA_NAV \
  --admission-bin ADMISSION --admission-sha256 SHA_ADMISSION
```

Le rapport est émis uniquement si les deux relectures typées retrouvent
le même instant source exact, depuis les mêmes octets approuvés. Un refus
du second moteur ne rend pas un rapport partiel. Aucune publication,
simulation de domaine, migration complète ou horloge partagée n’est
prouvée par cette option.

Après une interruption pendant la remise séparée, ajouter
`--verify-existing-navigation fichier-nav` et
`--verify-existing-admission fichier-admission` à cette même commande.
Cette option en lecture seule exige les deux fichiers distincts. Elle les
compare aux octets épinglés avant et après les deux relectures typées,
et refuse notamment un fichier remplacé pendant la vérification, même
par le même contenu. Le reçu n’atteste les fichiers locaux que si
`existing_members_verified` vaut `true`. Un membre absent ou altéré ne
déclenche ni réécriture, ni rejeu, ni rapport partiel. Utiliser un dossier
privé hors écriture concurrente : le reçu ne verrouille pas le dossier et
n’atteste pas l’état des chemins après le contrôle. Ce contrôle ne qualifie
pas la sauvegarde complète M06 ni une reprise d’un World intégré.

Le destinataire utilise `scripts/receive-neutral-world-cut.py` avec
les empreintes du conteneur et du plan, le binaire épinglé et
`--component navigation` ou `--component admission`.
Sans destination, il vérifie en lecture seule. `--publish NOUVEAU`
livre uniquement la composante vérifiée, sans remplacer de fichier.
Les deux composantes peuvent continuer séparément ; le conteneur
ne les transforme pas en une simulation synchronisée ni en un World
historique complet. Les modes journal et reprise de compaction restent
traités par leurs outils séparés.

Après réception de la coupure commune, `continue-neutral-world-cut.py`
prépare un plan sans lancer de programme externe, puis avance les deux
composants avec les binaires explicitement épinglés. Le mode de publication
exige l'empreinte du plan et produit un seul fichier neuf, en 0600 sous
Linux, seulement si les deux états se rouvrent et si leurs reçus concordent.
Une publication peut servir d'entrée à une nouvelle continuation. Une
branche différente ou un outil substitué ne peut pas réutiliser le plan.
Le navigateur, le module économie et le moteur JS ne sont pas requis.

Chaque composant effectue **son propre pas** : 100 ms d'entrée pour le
scheduler de navigation et 1 000 ms d'entrée pour le scheduler d'admission.
Le fichier contient deux résultats indépendants, pas des horloges
synchronisées ni une interaction entre composants. L'original ne change
pas. Les empreintes attendues doivent provenir d'un canal de confiance ;
cette vérification ne signe pas le contenu et ne reconstitue pas le World.

#### Scénario RNG autonome livré à côté de la coupure

`extend-neutral-cut-rng.py check` lie la coupure neutre et son empreinte
de revue au même JSON v3 épinglé, puis décrit un scénario Rust qui tire
une valeur par pas de 100 ms. `publish` exige le SHA-256 de ce plan et
crée un nouveau fichier privé ; le paquet neutre déjà produit est
encapsulé **octet pour octet**, sans changer son format ou son exécution.
Au choix, `receive` ressort le paquet original ou le scénario RNG
indépendant. La réception RNG reconstruit le checkpoint exact à partir
du plan pour refuser un scénario différent qui affiche pourtant le
même état initial.

Essai Linux avec le premier pas d'une vraie sauvegarde v0.4.126 : huit
tirages de suite correspondent aux valeurs du moteur JavaScript
historique initialisé au même état. Il s'agit du seul flux de tirages
livré dans ce membre. La navigation, les admissions et le RNG ne se
partagent pas un état vivant ; avancer le RNG ne rejoue aucun pas du
World et le paquet original reste inchangé.

### Capacité effective d’un lieu suspendu

Le mode mono-lieu refuse une suspension v3. La reprise conjointe
navigation–admissions ne la prend pas en charge non plus. Pour une
**carte d’admissions seule**, le profil complet Base à horloge peut figer
la capacité effective à zéro : passer `--freeze-effective-capacity
--clock-source-preflight --clock-bundle`, puis répéter la même option
avec `--clock-bundle --expect-clock-source-plan-sha256 SHA` en publication.
La preuve lie les octets historiques et la projection à la recette
ordinaire du paquet. Une file non vide sous une fermeture ou une
capacité historique mal formée bloque la projection. Le paquet conserve
la fermeture d’admission, pas la décision économique ni ses conditions
de réouverture. Ce mode n’introduit aucun moteur économique.

### Original neutral cut saved while paused

A paused original is not advanced automatically. Review the first joint
successor with `continue-neutral-world-cut.py --resume-paused-navigation`
in both the read-only plan and the publication invocation. The option
requires a genuinely paused original, becomes part of the reviewed plan,
and cannot be repeated on a successor. The private navigation copy first
checks a native resume receipt at the unchanged frontier, then applies
one ordinary step. The final successor binds both receipts; it is not
published if either owner fails. The original source and cut remain
unchanged. This is an explicit opening action for the two-component
continuation, not a reconstruction of a common live clock or a claim that
the three-component RNG path accepts paused roots.

### Identifier la prochaine vérification neutre

`python3 scripts/inspect-neutral-legacy-source.py SAUVEGARDE --neutral-next-check`
fonctionne sans importateur économie, moteur natif ou navigateur. Il indique
notamment si une enveloppe v3 nue peut être proposée à la revue neutre exacte,
si un journal ou une compaction exige les fichiers d'origine et une preuve de
rejeu, ou si un effet historique de domaine bloque cette projection. Les
versions anciennes ne sont orientées que vers les projections de navigation
bornées reconnues par le classificateur. Sans cette option, le rapport est
identique à `import-legacy-economy.py --classify-legacy-source`.

Une clé de premier niveau absente du catalogue v3 épinglé bloque les
projections neutres navigation et admissions, même si les octets ont été
de nouveau épinglés par l'opérateur. Le diagnostic utilise un libellé
fixe, sans exposer la clé ni sa valeur. Une clé connue ne garantit pas
qu'elle est préservée ou que sa valeur est prise en charge : le contrôle
typé et les décisions de projection restent nécessaires.

Le code retour est celui de la classification d'enveloppe, pas celui d'une
migration. Aucun fichier n'est réécrit, aucun journal n'est rejoué et aucune
empreinte fournie par un tiers n'est attestée. Un v3 orienté vers une revue
nécessite encore une source authentifiée et les vérifications typées.

La migration hors ligne d'une coupe neutre **v3** accepte jusqu'à 2 048
résidents pour la navigation et la remise conjointe avec les admissions,
dans les géométries épinglées existantes. Les anciennes coupes v1/v2 et la
démonstration HTTP restent limitées à 1 024. La recette ouvre et restaure
les deux membres indépendants d'une sauvegarde produite par v0.4.126 ;
elle ne mesure pas de débit garanti et ne rétablit pas un World complet.

Pour une coupure v3 **Base** ou **Est** contenant une suspension,
`review-neutral-world-cut.py --freeze-effective-capacity` conserve une
capacité effective nulle pour les seuls lieux suspendus de la géométrie
explicitement sélectionnée. La revue épingle les lieux et la source ; à
la publication et à la réception, les exécutables natifs relisent
séparément les deux membres. Sans option, ces sources restent refusées.
Le test Est reprend un lieu Est à zéro et un lieu Centre à trois ; un
successeur neutre conserve les deux valeurs dans chacun des membres.
Aucune capacité nominale derrière la fermeture, autorisation de
réouverture ni règle économique n’est transférée.

La première publication de la coupure et l’extraction d’un membre
confirment le nom seulement après synchronisation du répertoire sous Linux.
Un code de sortie `3` signifie que le nom a pu être créé sans accusé
durable. Ne pas supprimer ni republier automatiquement. Vérifier la
coupure existante avec `receive-neutral-world-cut.py` sans `--publish`,
en reprenant les empreintes de coupure et de revue indiquées, et en
vérifiant chaque membre avec son exécutable. Pour une extraction dont
l’accusé manque, ajouter `--verify-existing CHEMIN` : sa copie doit
correspondre exactement au membre vérifié. Cela n’avance aucun moteur
et ne certifie pas la tenue du disque après une coupure physique.

Pour continuer **seulement** navigation et admission, sans ajouter le moteur
aléatoire ni un module métier, `continue-neutral-world-cut.py --steps 2` à
`--steps 4` prépare un plan groupé à partir d'une coupure ou d'un successeur
pinné. La publication exige l'empreinte du plan groupé exact. Les états
intermédiaires sont contrôlés, mais seul le dernier est publié, dans le
format de reprise habituel. Le reçu liste leurs empreintes et compteurs.
Sur une archive à 2048 résidents avec `--same-elapsed`, quatre pas groupés
depuis le premier successeur donnent exactement les mêmes octets que quatre
reprises séparées ; un plan de deux pas ne permet pas d'en publier quatre.
Pour le premier pas ou le premier lot, les deux moteurs natifs relisent
d’abord leurs membres et vérifient l’instant exact épinglé par la revue,
sans avancer. Un membre valide seul, mais provenant d’un autre instant,
est refusé avant le calcul des pas. Les reprises ultérieures vérifient la
continuité de leurs nouveaux reçus ; elles ne reviennent pas à l’instant
initial.

Le parcours qui ajoute le tirage aléatoire autonome applique la même
validation des deux membres d’origine avant tout tirage. À la réception
d’un successeur, la reconstruction indépendante réexécute les contrôles
avant de reconstruire les trois membres. Une lecture de métadonnées seule
ne se présente pas comme une vérification native.

Cela ne migre pas le World complet et ne couple pas les états des deux moteurs.

Après une interruption de la publication des deux membres, un code de sortie
`3` signale un accusé incertain : le fichier peut déjà exister. Conserver
l'empreinte attendue indiquée, ne pas rejouer le lot pour obtenir un nouveau
fichier, puis vérifier l'existant :

```sh
python3 scripts/continue-neutral-world-cut.py --inspect-existing FINAL \
  --successor-sha256 SHA_FINAL --original-review-sha256 SHA_REVUE \
  --navigation-sha256 SHA_NAV --admission-sha256 SHA_ADMISSION
```

Ce premier contrôle vérifie la structure et les empreintes, sans exécutable
natif. Pour confirmer la reprise des **deux** propriétaires après une
publication potentiellement effectuée, relire les reçus natifs du même
successeur sans le rejouer :

```sh
python3 scripts/receive-neutral-successor-member.py FINAL \
  --successor-sha256 SHA_FINAL --original-review-sha256 SHA_REVUE --verify-both \
  --navigation-sha256 SHA_NAV --admission-sha256 SHA_ADMISSION \
  --navigation-bin NAV --admission-bin ADMISSION
```

Le contrôle exige les deux frontières exactes et les reçus conservés pour
le dernier pas, y compris le reste de temps d’admission quand il est
spécifié et le reçu de reprise après une pause. Il refuse un membre
valide d’une autre génération, même si le conteneur a été recalculé.
Il n’écrit ni ne rejoue le successeur et ne rend aucun rapport partiel.
Il ne vérifie pas toute la chaîne des parents, ne partage pas un état
vivant et ne garantit pas la persistance après une coupure physique.


Cette vérification lit et compare les octets et le dernier reçu. Elle n'exécute
aucun moteur, ne reconstitue pas les intermédiaires et ne garantit pas la tenue
du support à une coupure physique. Le refus ou l'absence de fichier ne prouve
pas que le système de fichiers n'a jamais publié le nom.

**Cas historiques 148 et 149 (vérifiés, périmètre d'origine).**
Dans le cas 148, chacun des 196 couples de nœuds du réseau de base est
comparé nœud par nœud à la sortie de `findRoadPath` de v0.4.126.
Le test Rust contrôle aussi la continuité, les deux extrémités, la stabilité,
l'indépendance des copies et le refus d'un indice invalide.
La fixture `road-node-paths-v0.4.126.tsv` contient uniquement ces sorties
(index de départ, d'arrivée, et séquence de nœuds).

Dans le cas 149, la preuve Rust reprend les assertions du test d'origine :
distance supérieure à 1 300, au moins deux nœuds valides, déplacement borné
et curseur dans la route. Le trajet de (1800, 300) à (430, 350) produit
les quatre mêmes nœuds et le déplacement **direct** sur trente secondes
donne, bit pour bit, la position archivée. Le point de reprise conserve ce
trajet. Un avancement **ordonnancé** de trente secondes, qui ne fait pas
partie de ce cas d'origine, ne force pas la mise à jour de cet agent.
Ces preuves ne vérifient ni tous les comportements d'ordonnancement, ni
la parité du World complet.

Pour distinguer une cadence normale d'un trajet bloqué, le binaire neutre
accepte `resident-schedule base|east CHECKPOINT ID`. Il indique la dernière
mise à jour, la cadence et le prochain tick éligible à distance et position
d'observateur inchangées. Le résultat est en lecture seule et ne promet ni
mouvement ni arrivée. En pause, aucun tick éligible n'est annoncé. Dans le
cas 149, la première mise à jour prévue au tick 50 est effectivement
observée après 60 secondes simulées, sans modifier la règle d'ordonnancement.

Le moteur de navigation peut aussi changer la destination d’un résident
hors interface avec `set-destination base|east CHECKPOINT CLÉ ID X Y TICK`.
Le nouveau trajet est calculé sur le réseau courant sans avancer le temps.
Le tick protège contre une commande nouvelle envoyée après un changement
d'horloge, mais ne verrouille pas les autres commandes du même tick.
Une clé toujours présente dans la fenêtre de reçus rejoue le résultat
initial sans rétablir l'ancienne destination. Une commande fraîche avec
un tick obsolète laisse les octets intacts. Le contrôle utilise une
coupure archivée et ne reproduit pas l'activité métier du résident.

Après une réponse perdue à `set-destination`, consulter les reçus du fichier
existant avec `destination-receipt-list base|east CHECKPOINT`. Fournir une à
128 lignes ASCII `CLÉ<TAB>ID<TAB>X<TAB>Y<TAB>TICK` terminées par un saut de ligne.
Le binaire lit une seule sauvegarde, sans rejouer ni écrire. Un reçu
correspondant prouve l'enregistrement de cette demande, pas que sa destination
est encore active. Un conflit et un reçu inconnu ou évincé sont distingués ;
l'absence n'établit pas que la commande n'a jamais été appliquée.

Les routes du graphe neutre sont inspectables sans écriture avec
`road-route base|east CHECKPOINT DÉPART ARRIVÉE`. La réponse distingue un
trajet vide d'un trajet accessible. Pour modifier un tronçon existant,
`road-edit base|east CHECKPOINT CLÉ A B open|closed TICK` applique une
fermeture ou une réouverture au tick demandé sans avancer le temps.
Le reçu conserve le résultat initial même si le tronçon a ensuite changé
d'état ; le rejeu ne modifie pas la sauvegarde. Ce graphe ne prédit pas
la marche ni l'admission d'un résident.

`observer-at base|east CHECKPOINT CLÉ X Y TICK` déplace uniquement le
point d'observation qui règle la cadence de mise à jour. La commande ne
déplace aucun résident et ne fait pas avancer l'horloge. Elle refuse
une coordonnée hors carte ou un tick obsolète. Dans le cas 149, placer
l'observateur près du résident resté en pause garde son état exact ; après
reprise, il devient éligible au tick 51 au lieu du tick 100. Relire le reçu
après un autre déplacement ne remet pas l'observateur à l'ancienne position.

Après un accusé incertain de `road-edit` ou `observer-at`,
`control-receipt-list base|east CHECKPOINT` lit jusqu'à 128 demandes depuis
une sauvegarde unique, sans rejouer ni écrire. Les lignes ASCII d'entrée
sont `road<TAB>CLÉ<TAB>A<TAB>B<TAB>open|closed<TAB>TICK` ou
`observer<TAB>CLÉ<TAB>X<TAB>Y<TAB>TICK`, chacune terminée par un saut de ligne.
L'ordre de sortie est celui des demandes ; une ligne invalide refuse la
liste entière. Un reçu correspondant ne prouve pas que le changement est
encore actif. Un reçu inconnu ou évincé ne prouve pas la non-application.

### Renewal and expiry: exact queue branch

The last six rows of `fixtures/admission-fifo-v0.4.126.tsv` characterize
the renewal branch of historical case 179. A fresh archived `Occupancy`
run compares these rows directly with its observed queue. Resident 3
arrives first at 1, resident 2 at 2; renewing resident 3 at 3500 keeps
the original order and first-arrival time. At 3603 the second resident
expires, the first is retained at the exact 3600-second idle boundary
(7100), and expires one second later. The same 27-row fixture runs
through the Rust queue in workspace CI.

The same private-reference test independently opens a real archived v3
World capture in the native navigation owner and reopens the checkpoint
at the corresponding scheduler cuts. Scope is queue renewal and expiry;
no economic rule is executed, no household or complete World compatibility
is inferred, and this result alone does not close M07-01.

### Nested queue and closure samples

The [nested sample table](legacy-nested-format-shapes.tsv) pins five
populated shapes instead of using an empty-array placeholder. The exact
archived reader and writer preserve two forms of admission row (with and
without a separate renewed timestamp), the capacity pair and the separate
service queue. The road control produces the old packed scalar form. Tests
refuse duplicate residents/rows and renewal before admission on the
reference. Matrix drift reports only profile and field names, never a
payload or coordinate. The adapter dispositions are explicit boundaries,
not claims of receiving the entire historical state. In particular a
service-queue row is not a neutral admission row. More populated modes,
nested records and full parity are still open.

For the two observed journal array encodings, the nested matrix records
two different layouts: the two-cell sparse index/value change, and the
four-cell replacement of the sampled four-resident column. The verifier
also reopens a byte-exact copy of the archived base and journal, confirms
that both arrays and the pause survive, and checks that neither source nor
copy is rewritten by the read. The four-cell width is a fixture property,
not a universal population width. Neither array representation is an
independent Rust receiving format.

### Un pas natif avec une observation de sa propre admission

Sur un checkpoint de navigation déjà importé, le moteur peut avancer un
pas fixe et publier au même instant une position et l'état d'admission
d'un lieu :

```sh
simumonde-historical-navigation observed-step base checkpoint.bin \
  observed-step-example-001 0 0.75 1 clinic
```

Le tick `0` et la vitesse `0.75` sont les valeurs attendues avant le pas ;
utiliser celles du checkpoint. La réponse donne le nouveau tick, l'heure
simulée, la position du résident, l'indice du lieu dans les places
d'admission, sa capacité, sa présence, son dépassement et la taille de sa
file. Tous viennent du même propriétaire du checkpoint, sans ouvrir de
deuxième carte ni relire un état postérieur. Le résultat et son reçu sont
publiés avec l'état. Un pas frais est refusé avec une horloge en pause,
une dette de planification, un tick ou une vitesse inattendus, un
résident inconnu ou un lieu sans contrôle d'admission. Le tick n'est pas
une version de chaque commande : un réglage effectué au même tick n'est
pas exclu par cette seule précondition.

Rejouer les mêmes paramètres et la même clé, tant que son reçu est
conservé, renvoie l'observation originale et ne refait pas le pas, même
si une capacité a changé ensuite. Réutiliser la clé avec un résident
ou un lieu différent entraîne un refus. Un reçu évincé n'est pas une
preuve de non-exécution.

Le test de référence crée deux sauvegardes avec le moteur historique
épinglé, Base et Est, puis compare un pas sans déplacement : tick,
heure, position et quatre mesures du lieu identiques. Le test Rust
contrôle aussi la restauration, un refus sans écriture et la demande
altérée. Ce périmètre ne porte pas les décisions des agents, l'économie,
les services, les effets de soins ni le World entier.

Après une réponse perdue, préférer la lecture du reçu à une nouvelle
soumission. Une lecture compare jusqu’à 128 demandes au même checkpoint
publié, sans avancer le moteur ni renouveler une clé :

```sh
printf '%s\t%s\t%s\t%s\t%s\n' observed-step-example-001 0 0.75 1 clinic |
  simumonde-historical-navigation observed-step-receipts base checkpoint.bin
```

Les lignes ASCII doivent se terminer par un saut de ligne et contenir la
clé, le tick avant le pas, la vitesse, le résident et le lieu. Le résultat
indique le tick actuel de la sauvegarde et, dans l’ordre des demandes,
l’observation historique correspondante, un conflit, ou un reçu inconnu
ou évincé. Une ligne invalide refuse toute la liste. Une observation
retrouvée prouve le reçu retenu, pas l’état actuel du lieu. Un reçu
inconnu ou évincé ne prouve pas qu’un pas n’a jamais eu lieu. La lecture
ne répare pas une sauvegarde indisponible et n’est pas une garantie après
panne physique du support.

### One frontier for admissions in two regions

Given an already published native East checkpoint and its expected tick,
query both the Central clinic and the East venue without advancing time:

```sh
printf '1\tclinic\n3\tmarket-east\n' |
  simumonde-historical-navigation observe-frontier east navigation.bin 5
```

The versioned JSON response includes one tick and time for the entire
report. Each ordered row gives a resident’s coordinates and route
cursor/length plus the selected venue’s occupancy, capacity and waiting
count. The two selectors are independent; the row does not assert that
the resident is inside, queued at, or travelling to the venue. Up to 128
pairs are allowed. Unknown residents, wrong geometry, a tick mismatch,
and an invalid final row produce no report. A held Rust session also
refuses a published checkpoint replaced by a same-tick command. A new
invocation at the same tick can see newer same-tick changes: the tick
is not itself a revision identifier. The command never writes or
promotes a checkpoint.

The pinned v0.4.126 archive test imports one East save, reopens the same
Rust owner on six successive boundaries, and compares Central and East
position/admission observations against the original scheduler. Both
queues form; after one Central departure, only Central admits its waiting
resident, while the East waiting count stays at one. This demonstrates
one neutral mobility/admission scenario (M01-04, M06-02), not the legacy
World contract, clinic treatment, market activity, or general parity.

### Evacuation from a closed segment (historical case 240)

The three rows of `fixtures/road-evacuation-v0.4.126.tsv` come from
the unmodified v0.4.126 `tests/road-closure.test.mjs` scenario: close 1–2
while the agent is at (850,690) and travelling to (1600,690). Observe after
closure and after the original two direct agent calls at 28900 s and
28901 s. The first point is within 260 units of the observer, but the
original direct calls never initialize the spatial grid (only `World.step`
does), so the physical step cap does not apply. This evidence
covers the direct per-agent navigation transition, not the world scheduler,
its business state, or migration of a historical save.

A separate Rust-only scheduled evacuation starts from the same geometry,
then saves mid-route and reopens into a fresh native navigation world. The
scheduled owner updates the agent timestamp; subsequent steps match the
uninterrupted Rust run. An agent timestamp later than the checkpoint's clock
is rejected without changing the route, closure or clock. This is native
recovery evidence, not equivalence to the two legacy direct calls: the
scheduled path applies the physical movement cap and the historical World
contract still has wider state.

Case 299 covers arrival diagnostics only. The pinned archive trace and the
native navigation run agree on the two positions, one cumulative arrival
in activity class 3, and destination durations of 6 and 12 agent-seconds.
A fresh native navigation checkpoint restores the positions but not the
diagnostic counters. Resetting the live counters does not change the
checkpoint bytes. This does not claim that the full historical World or
its activity state can be restored by a navigation checkpoint.

### Attente spatiale distincte du temps à destination (cas 300)

Sur la population archivée de 34 agents et les pas 83 et 84, le seul
déplacement bloqué conserve exactement les coordonnées observées. Le
diagnostic natif cumule 6 secondes-agent d’attente, aucune à destination,
un détour différé et un mouvement bloqué. Le pas suivant, où l’agent
n’est pas dû, ne recompte pas l’attente. La fixture numérique est
reproductible avec `scripts/generate-legacy-wait-fixture.py`, Node 24 et
l’archive d’origine fournie localement. Ce test n’étend ni la reprise
complète de World ni les garanties des autres configurations de mobilité.
