# Migration coverage / Couverture de migration

Reference: V0.4.126 (iteration 127), SHA-256 verified against its sidecar. Original V0.4 (iteration 1) recovered and SHA-256 3c4e18b9ffb5698e69a991fc2956d98efa6ed9bfaa51b368e07f0bf23ae1efbb matches the descendant metadata. Both originals remain outside Git. Historical branch reconciliation remains open.

The source inventory includes 15 selected runtime modules (2,042 physical lines, including comments and blanks; excludes presentation, tests and tooling). This is an initial scope inventory, NOT a functional-line denominator or an estimate of migration completion. Source-line coverage, exhaustive feature coverage and full behavioral parity rates stay null until audited mappings exist. Do not equate Rust test count to migration percentage.

| Reference module | Physical lines |
|---|---:|
| src/core.mjs | 1430 |
| src/scheduler.mjs | 86 |
| src/mod-sdk.mjs | 12 |
| src/occupancy.mjs | 107 |
| src/payroll-index.mjs | 11 |
| src/place-registry.mjs | 13 |
| src/render-adapter.mjs | 19 |
| src/render-stream.mjs | 26 |
| src/service-economy.mjs | 22 |
| src/spatial.mjs | 63 |
| outils/backend.mjs | 189 |
| outils/command-receipts.mjs | 11 |
| outils/persistence.mjs | 17 |
| outils/save-lock.mjs | 13 |
| outils/navigation-observer.mjs | 23 |

The inventory TSV has 320 ordered historical test entries derived from the recorded successful TAP report, with 11 preliminary partial evidence links, 309 unassessed and zero certified full test equivalents. A partial link is not a passed historical test; titles alone are insufficient to establish assertion-level parity. A fresh complete reference run passed 320/320 (4641.475453 ms). Browser E2E is still unverified.

## Initial function/behavior map

| Reference | Rust | Status |
|---|---|---|
| core.mjs World.rand | core rng | tested transition fixtures |
| scheduler.mjs advance/reset/freeze | core scheduler | partial |
| scheduler.mjs telemetry | core telemetry | partial |
| core.mjs World constructor | agents LegacyPopulation | tested selected columns |
| core.mjs World.step LOD and needs | core lod; agents needs/world/driver | partial; movement/services/economy stubbed |
| core.mjs decide lines 572–581, 603 | agents decision select_activity/replan_delay | validated component; 22 reference observations (CI 46527931501) |
| core.mjs decide remaining lines | none | pending: destination retention, partner, route, queue, RNG order |
| core.mjs _agentStep urgency and movement | none | pending |
| core.mjs remaining economy, services, social, save, other modules | none or inventory pending | pending |

Maintain a stable, exhaustive function and assertion inventory before reporting global percentages. Full test coverage = certified historical test equivalents / 320, not number of Rust tests. Mark verified only after all assertions are mapped and run against a validated Rust head; partial never contributes to the numerator.

## Candidate 135 — decision continuity

- Historical `World._agentStep` lines 870–888: pure urgent-decision gate, continuing care, food waiting, unreachable-route guard. 28 observed calls with external eligibility/geometry inputs controlled.
- Historical `World.decide` lines 582–595: retain arrived workplace or queued destination, 420-second deadline. 13 observations with external routing stubbed; historical RNG and cancellation counts recorded, but Rust only verifies the pure retention result, not integrated RNG or queue mutation.
- Candidate inventory: 21 partial, 299 unassessed, 0 certified full, total 320. Pending CI; full source/feature/parity denominators still unknown. No new complete test equivalence claimed. Prior verified counts remain in the official iteration register until merge.


Validation 2026-12-01: candidate 135 merged as `26c3a41e9a8ff59459d53e19fde36a29e4b036c8` after successful CI run 46597265562 on Linux, Windows and macOS (format, check, clippy, tests and isolated profiles). Pure predicates only; integrated queue, routing and RNG parity remain unverified. Historical inventory: 21 partial, 299 unassessed, 0 fully verified.

## Candidate 136 — stateful agent decision transaction

Reference SHA-256 verified against sidecar; V0.4.126 metadata iteration 127, 320/320 historical tests freshly rerun (5404.901473 ms). Ten observations from actual World.decide with controlled eligibility, real historical RNG and a stub returning 600 m for routing. The full legacy profile composes existing selection and continuity rules, commits activity, rounded goal, route columns, next decision and RNG atomically after route validation. Partner home selected for eligible strong household bonds. Queue cancellation is an explicit effect only; caller owns queue and route planning. No actual queue mutation, full tick-loop integration or road graph port yet. Three Rust tests written, pending CI. No additional dependencies or license. Historical inventory remains 21 partial, 299 unassessed, zero certified full; global denominators remain null. No comparative performance or browser validation. Counter remains 135 pending CI and merge.


Validation: iteration 136 merged as `d4104eb0344d23666c9f0a4eb81333768434259d` after successful [CI 46609039070](https://github.com/Gladius33/SimuMonde/actions/runs/46609039070). All three OS jobs passed format, check, strict clippy, workspace tests and nine isolated profiles. Linux logs explicitly confirm all three transaction tests. 32 workspace tests per platform; 10 reference cases with stubbed route planning, 21 partial historical links, 299 unassessed, zero certified full. No new reference run in this qualification step. No full-world parity, queue mutation or comparative performance claim.

## Candidate 137 — sparse FIFO admission queue

Verified reference V0.4.126 checksum against its sidecar. Actual reference occupancy tests: 34/34 passed (219.469408 ms); generated 20 queue observations from historical Occupancy methods. Port of occupancy.mjs AdmissionQueue: renewal, order, arbitrary cancellation, strict last-contact expiry, atomic typed snapshot restoration and read-only age statistics. Sparse linked BTreeMap avoids tombstones and per-agent allocation, with logarithmic lookup rather than the historical hash-map average complexity; no performance claim. Navigation feature only; no dependency or license change. Three Rust tests written, pending CI. Geometry, capacity gate, multiple-building reverse index, JSON encoding and world integration remain pending. Candidate inventory: 27 partial, 293 unassessed, zero certified full; global denominators remain null. Official iteration 136 until validated merge. M01/M02 remain open; this is a prerequisite for world decision and navigation integration.


Validation: iteration 137 merged as `bf35bde39f9baa82c68a76546f424bfabecd7377` after successful [CI 46611518312](https://github.com/Gladius33/SimuMonde/actions/runs/46611518312). Initial format-only failure corrected. Linux logs explicitly confirm all three admission tests. All three OS jobs succeeded. Historical archive checksum reverified and 34/34 occupancy tests rerun (215.540088 ms); all 20 recorded FIFO rows reproduced. 35 Rust workspace tests per platform; 27 partial historical links, 293 unassessed, zero certified full. No full occupancy parity, comparative performance or world integration claim.

## Candidate 138 — multi-building admission and occupancy

Added closed rectangle/segment intersection, building capacity gating, sparse reverse index, admission commit, movement counters, cancellation, expiration, closure and atomic queue snapshot restore. Actual historical Occupancy instrumentation produced 18 multi-building observations against the SHA-256 verified V0.4.126 archive. Three Rust tests written, pending CI. Checked underflow and overflow are deliberate safety differences from Uint32Array wrapping. Reverse index uses ordered sets rather than historical singleton optimization; movement scans buildings twice, and pruning collects expired IDs. No benchmark or complexity superiority claimed. Spatial grid rebuild, incidental distant cancellation, full-building fast path, JSON and world-loop integration remain open. No new dependency or license. Candidate inventory: 28 partial, 292 unassessed, zero certified full; global denominators remain null. Official iteration 137 pending successful CI and merge.


Validation: iteration 138 merged as `343a10eaad293100dc2d5ccb5a1db73e19ce81c6` after successful [CI 46613752183](https://github.com/Gladius33/SimuMonde/actions/runs/46613752183). All three OS jobs passed format, check, strict clippy, workspace tests and nine isolated profiles. Linux logs explicitly confirm all three multi-building occupancy tests. 38 workspace tests per platform; 28 partial historical links, 292 unassessed, zero certified full. No new reference run in this qualification step, full-world parity or performance claim.

## Candidate 139 — deterministic road routing

Reference V0.4.126 archive checksum checked against sidecar and iteration 127 metadata inspected. Actual navigation-ledger and navigation-observer suites: 10/10 passed (603.678343 ms). Generated 11 observations from historical World._setDestination, including isolation, closed roads, direct threshold, detour access and exact paths. Ported 14 nodes, 15 edges, strict Dijkstra tie breaking, closed-segment crossing, fallback access, unreachable sentinel, route distance and stable junction lanes; adapter to existing decision route proposal in legacy-full. No route cache yet: repeated queries allocate temporary paths and may be slower; no performance claim. Geometry input is checked, not silently clamped. No new dependency or license. Three Rust tests written, pending CI. Dynamic closure-triggered agent replanning, movement and spatial collisions remain open. Candidate inventory: 31 partial, 289 unassessed, zero certified full; global denominators remain null. Official iteration 138 pending successful CI and merge.


Validation: iteration 139 merged as `46949325dfd8b36afdc5f04d372e61e5128d1583` after successful [CI 46621357691](https://github.com/Gladius33/SimuMonde/actions/runs/46621357691). Three OS jobs succeeded; Linux logs confirm all three road tests. 41 workspace tests per platform, 31 partial historical links, 289 unassessed, zero certified full. Reference route evidence recorded in candidate report. No fresh local reference run or performance claim in this qualification step.

## Candidate 140 — spatial grid and swept collision

Verified V0.4.126 archive checksum; actual spatial and occupancy suites passed 58/58 (319.669579 ms). Generated eight observations from actual historical SpatialGrid using Float32Array coordinates. Ported intrusive grid with incremental updates, clamped cell keys, density, exact rectangle counts, capacity admission and swept-disc collision with 512-check budget and separate refusal counters. The grid retains no coordinate copies. Checked inputs and a bounded allocation cap intentionally reject invalid dimensions. Logical array payload for 100000 agents at 2400x1600 and 4 m cells is 3128008 bytes (not measured RSS). Three Rust tests written, pending CI. World integration, rectangle candidate enumeration and detour orchestration remain open. No new dependency or license. Candidate inventory: 40 partial, 280 unassessed, zero certified full; global denominators remain null. Official iteration 139 pending successful CI and merge.


Validation: iteration 140 merged as `9e0acb3e6bbaf554e64a3cb5b9adf5f3aa6b4707` after successful [CI 46623303407](https://github.com/Gladius33/SimuMonde/actions/runs/46623303407). Initial rustfmt-only failure corrected. Three OS jobs succeeded; Linux logs confirm all three spatial tests. 44 workspace tests per platform, 40 partial historical links, 280 unassessed, zero certified full. Reference 58/58 spatial and occupancy tests and eight fixture cases recorded above; logical array payload, not measured RSS. No full-world parity or performance claim.

## Candidate 141 — primary route movement

Reference V0.4.126 SHA-256 checked again. Generated eleven observations by calling actual historical World._agentStep with fixed routes, decisions disabled, and controlled spatial fraction where needed. Ported one-junction cursor advancement, exact closed-network threshold, open-network junction lanes only for populations above 32, 1.8 m/s travel, local 8 m cap, unreachable route stop, Float32Array rounding, arrival detection and conservative idle time after direct arrival. Three Rust tests written, pending CI. This is a pure primary plan and commit; real grid/occupancy orchestration, detours, movement metrics and world mutation remain pending. No new dependency or license; no new full reference suite run or comparative performance claim. Candidate inventory: 42 partial, 278 unassessed, zero certified full; global denominators remain null. Official iteration 140 pending successful CI and merge of this candidate.


Validation: iteration 141 merged as `f2b86bb8e9fc2afb702a37b89a08996b32e8148f` after successful [CI 46624016645](https://github.com/Gladius33/SimuMonde/actions/runs/46624016645). Initial rustfmt-only failure corrected. Three OS jobs succeeded; Linux logs confirm all three primary movement tests. 47 workspace tests per platform, 42 partial historical links, 278 unassessed, zero certified full. Reference 11 fixture cases recorded above; collision/admission orchestration remains pending. Next detour fixture and generator are prepared in commit b916d6af61d40ea55bba72f6127ce737d1d62a07 (branch prep-detour-reference-142), nine actual observations; cherry-pick only that preparation commit into the next candidate. No full-world parity or performance claim.

## Candidate 142 — bounded forward detours

Reused the prepared nine-case fixture from commit b916d6af61d40ea55bba72f6127ce737d1d62a07. V0.4.126 archive SHA-256 verified against sidecar; actual full Node test suite 320/320 passed (5149.420926 ms). The nine fixture rows were regenerated with actual World._agentStep and controlled collision responses. Ported phase/slot eligibility, alternating sides, 45-degree and steeper forward movement, refusal-specific attempt limits, closed-road and final-arrival guards, callback-based admission. Two Rust tests added; local Cargo unavailable; CI pending. Full movement transaction, real gate orchestration and metrics still pending. No new dependency or license. Official iteration 141 until CI and merge.


Validation: iteration 142 merged as `16930673976f906c8cf9bc8153fc3f83af6d05fe` after successful [CI 46627057704](https://github.com/Gladius33/SimuMonde/actions/runs/46627057704). All three OS jobs passed; Linux logs confirm both detour tests and 49 workspace tests. Full historical suite rerun 320/320, nine actual detour observations reproduced. Historical inventory: 47 partial, 273 unassessed, zero certified full. No full-world parity or performance claim.

## Candidate 143 — occupancy reconstruction and incidental requests

Nine actual historical trace rows, 34 historical occupancy tests passed, two Rust tests added. Derived counts rebuilt atomically from the spatial grid; incidental admission requests cancelled outside the 40 m margin, destination requests retained; reference area-based capacity and read-only gate. Candidate developed concurrently with 142, then integrated into the latest main tree before requalification. No additional dependencies; official counter remains 142 until validated merge.


Validation: iteration 143 merged as `f045be5718ea6727de26f41861578ef80220d312` after successful [CI 46627728269](https://github.com/Gladius33/SimuMonde/actions/runs/46627728269). Three OS jobs succeeded; Linux workspace log confirms 51 tests with no failures, including both new reconstruction tests. Historical reference observations and 34/34 occupancy tests recorded in candidate report. Inventory: 52 partial, 268 unassessed, zero certified full. No full-world parity or performance claim.

## Candidate 144 — coordinated mobility

Compose the existing movement plan, spatial gates, occupancy and detour policy in a navigation-only owner. Coordinates, grid and derived occupancy commit together; invalid frame inputs are rejected before mutation. The queue retains legitimate refusal effects; obsolete incidental requests are cleared. Three new Rust regression tests, CI pending. Gate ordering is a candidate composition pending differential confirmation against the original archive. No new historical tests certified or reassigned; no performance claim, new dependency or license. Official iteration remains 143 until verified merge. Dynamic road replanning, full scheduling and movement metrics remain open.

Validation: iteration 144 merged as `73f994de8ac09557fe10fdbcf7761d2e00e32824` after successful [CI 46631002357](https://github.com/Gladius33/SimuMonde/actions/runs/46631002357). All three OS jobs and nine selective profiles succeeded; Linux workspace log confirms 54 tests, including all three coordinated mobility regressions. Historical inventory remains 0 verified, 52 partial, 268 unassessed. No fresh historical archive verification, complete movement parity or benchmark claim. Gate order and full world integration remain pending differential review.

## Candidate 145 — bounded deterministic road cache

Reconciled with iteration 144. Cache all destination paths for a source on first use; invalidate only when the closure state changes. Reuse borrowed cached paths in route search. Two regression tests, no new dependency, no benchmark or historical parity claim. Official iteration remains 144 until verified merge. Historical inventory unchanged.

Validation: iteration 145 merged as `521fc4803accea0677d62b8d0295324a71bdebbc` after successful [CI 46631506242](https://github.com/Gladius33/SimuMonde/actions/runs/46631506242). All three OS jobs and nine selective profiles succeeded; Linux workspace log confirms 56 tests including both cache regressions. Both reference archive SHA-256 values independently matched the recorded hashes; ZIP CRC checks passed (original 43 entries, 70899 bytes; latest 130 entries, 219876 bytes). V0.4.126 historical suite rerun: 320/320, 4967.668891 ms. Inventory remains 0 verified, 52 partial, 268 unassessed. No benchmark or full-world parity claim. Reference inspection identified gate order in mobility requiring correction: primary swept collision before rounded endpoint cell admission, including distant cell admission; detours use both endpoint checks. Correct in next functional candidate.

## Candidate 146 — reference movement gate ordering and metrics

Verified V0.4.126 archive and instrumented the actual World._agentStep with real SpatialGrid and Occupancy in nine cases, including partial local progress before a saturated cell, distant capacity, building admission and detours. Primary collision precedes rounded endpoint admission; detours check both endpoints; cell limits apply at distant LOD too. Movement metrics cover blocked reason, detours, arrivals and simulated wait/destination seconds, with activity counters when behavior is enabled. One new Rust test covering nine observations, pending CI. Historical inventory remains unchanged; no full-world parity claim. Official iteration 145 pending qualified merge. Road closure replanning is separate.

### Qualification confirmed — iteration 146

PR #21 merged (`3b022ecf36b7f2d99c1c72db40761fb5801f39f9`). CI 46632876356 passed Linux, Windows and macOS: 57 Rust tests per platform, including nine reference mobility observations in one differential test; nine selective profiles retained. Initial formatting failure corrected. Historical inventory remains unchanged; no full-test equivalence claimed.

### Candidate 147 — selective dynamic road replanning

Eight actual reference observations and two Rust tests. Stage affected routes before topology commit, preserve goals and unaffected routes and admission queues, retry unreachable routes on reopening. No causal world event orchestration yet. Reconciled with iteration 146; official counter remains 146 pending successful CI and merge.

### Qualification confirmed — iteration 147

PR #22 merged (`effa8071fa5e98581ea05f49041bc4506188165d`). Reconciled CI 46633268659 passed Linux, Windows and macOS: 59 Rust tests per platform including eight historical observations and invalid-change atomicity; nine selective profiles retained. Initial formatting failure corrected. Historical inventory remains unchanged; no full-test equivalence claimed.

### Candidate 148 — exact spatial candidate queries

Eight actual reference observations and two Rust tests. Reusable result buffer, inclusive rectangle boundaries and reference traversal order, including incremental updates and rebuild. This supports future service selection without full population scans. Official counter remains 147 pending qualified merge.

### Qualification confirmed — iteration 148

PR #23 merged (`5846f2af7a6dddebd7641849e4c461e2494427bf`). Reconciled CI 46633711421 passed Linux, Windows and macOS: 61 Rust tests per platform including eight historical exact rectangle observations and invalid-input buffer preservation; nine selective profiles retained. Initial formatting failure corrected. Inventory audit after qualified iterations 146–148: six newly partial mappings (235, 237, 294, 297, 300, 304), and additional evidence for existing partial mappings 161 and 257. These are isolated behavioral overlaps, not full historical scenarios; in particular saving, integrated scheduling, multi-agent and food-activity cases remain to be demonstrated where relevant. Total: 0 fully verified, 58 partial, 262 unassessed, 320 total. Functional source volume, feature coverage and overall behavioral parity remain null. No benchmark or MVP claim.

## Candidate 149 — scheduled world mobility stage

Both reference archives independently matched the recorded SHA-256 values. Generated ten checkpoints across 55 actual V0.4.126 World.step calls for three agents in near, medium and distant LOD; fixed goals, decision suppression, empty occupancy places and disabled service/economy stages isolate navigation. Rust world stage owns clock, rebuilds indexes each tick, prunes expired admissions, uses historical per-slot elapsed time and deterministic LOD cadence, supports pause and observer updates. Two Rust tests, including exact Float32 position bits and timestamps across the trace. Full decision, needs, service and economy composition remains pending. No new dependency or CI configuration; inventory and official iteration remain unchanged pending qualification and merge.

Qualification: PR #24 merged as `fbeba397877be845e18977e29f828c13c7b055fa` after successful [CI 46649730829](https://github.com/Gladius33/SimuMonde/actions/runs/46649730829). All three OS jobs and nine selective profiles succeeded; Linux logs confirm 63 tests including both clock and pause regressions. Initial formatting failure corrected. Historical inventory remains 0 verified, 58 partial, 262 unassessed. No full-world parity, benchmark or MVP claim.

## Candidate 150 — shared mobility and needs clock

Compose existing abstract physiological and social needs after scheduled movement using the actual final arrival state and current activity. Each agent's elapsed interval is consumed once; modular builds without behavior or needs keep the movement-only API. Ten checkpoints generated from 55 historical ticks with fixed goals and isolated decisions, services and economy. One new Rust test pending qualification. No clinical claim, new dependency or CI configuration; historical inventory unchanged.

Qualification: PR #25 merged as `d6588b9db233f7b9057baeae7a0378e216dd7525` after successful [CI 46650209216](https://github.com/Gladius33/SimuMonde/actions/runs/46650209216). All three OS jobs and nine selective profiles succeeded; Linux logs confirm 64 tests including the new ten-checkpoint mobility/needs regression. Initial formatting failure corrected. Added clock/pause evidence to existing partial mappings 45 and 48; no new fully reproduced historical scenarios. Inventory remains 0 verified, 58 partial, 262 unassessed. No full-world parity, benchmark, medical fidelity or MVP claim.

## Iteration 151 — autonomous decision composition

PR #27 merged as `15f114ad8605caf761f2ab35d6d94a77280fff4b` after [CI 46653997600](https://github.com/Gladius33/SimuMonde/actions/runs/46653997600) succeeded on Linux, Windows and macOS with 65 workspace tests per platform (Linux log count) and nine isolated profiles. Initial formatting failure corrected. Decisions now run before movement and needs for due slots in legacy-full; use existing urgency/continuity predicates, route owner, cancel obsolete admission requests, report food-wait cancellation to caller. One integrated regression. Eligibility is externally resolved; service accounting, household effects, rest/social decision deadlines and full-world differential parity remain pending. Both reference archive SHA-256 values rechecked; 37 historical service-capacity and autonomous-cycle tests passed locally (2187.511842 ms). Historical inventory unchanged: 0 fully verified, 58 partial, 262 unassessed. No new dependency or CI configuration. No full-MVP claim.

## Iteration 152 — clinic service queue

PR #28 merged as `6b34f3668661af7e5300240358f15006e41a7fc5` after reconciled [CI 46654426393](https://github.com/Gladius33/SimuMonde/actions/runs/46654426393) passed Linux, Windows and macOS with 67 workspace tests per platform (Linux log count) and nine isolated profiles. Initial formatting failure corrected. Independent physiology feature: absolute-time slots, priority and 60-second ordinary reservation, rotating ties, stock bound, one treatment per pass, abandonment. Two Rust tests. Targeted actual V0.4.126 observation confirmed selected slots {2,4,5,6}, four remaining and six medicine units after treatment, four abandoned and zero remaining after departure; same selected set and queue counts in Rust tests. External caller resolves arrivals, closure and stock, applies abstract health effects and owns persistence. No full service/economy integration or clinical validity claim. Four newly partial historical mappings (253, 263, 265, 266); 0 verified, 62 partial, 258 unassessed. No dependencies or CI changes.

## Iteration 153 — conservative work period credit

PR #29 merged as `a7b899f77e072b4ff7a1fa7e7b7c303560d51d17` after reconciled [CI 46654855032](https://github.com/Gladius33/SimuMonde/actions/runs/46654855032) passed Linux, Windows and macOS with 70 workspace tests per platform (Linux log count) and nine isolated profiles. Initial formatting failure corrected. Independent economy feature: compute 1200-second work periods and exact Float32 residual from validated arrival evidence; no retroactive pay for travel, blocked approach or changed destination. Three tests including seven actual historical observations regenerated from V0.4.126 World._agentStep using reference-only instrumentation. Full historical Node suite rerun: 320/320, 4836.249335 ms. Six newly partial mappings (8, 9, 13, 14, 15, 16); 0 fully verified, 68 partial, 252 unassessed. Payment, production and saved-state integration remain pending; no full-world parity, medical validity or MVP claim. No new dependency or CI configuration. Next independent lots: service eligibility/food waiting, clinic effects and integration, work credit bridge and economic transactions; reconcile according to dependencies.

## Iteration 154 — food service queue

PR #30 merged as `931a224b449322acd930b5db6569afdd75a43477` after [CI 46659264502](https://github.com/Gladius33/SimuMonde/actions/runs/46659264502) succeeded on Linux, Windows and macOS with 72 workspace tests (Linux log count) and nine isolated profiles. Initial formatting failure corrected. Independent economy feature: single-market FIFO with rotating ties, absolute-time throughput, failed purchases do not consume slots, cancellation and abandonment metrics. Historical V0.4.126 observation: at tick 5, 12 eligible customers, 8 served (slots 5–11 and 0), 4 waiting (slots 1–4). Both reference archive SHA-256 values matched; full Node suite 320/320 (4595.371467 ms). Four new partial mappings (252, 261, 262, 264); 0 fully verified, 72 partial, 248 unassessed. Caller supplies consecutive time intervals, eligibility and transactional purchase; multi-market shared waiting, actual food purchases, persistence and full-world integration remain pending. No new dependency or CI configuration.

## Iteration 155 — clinic service integrated in the clocked world

PR #31 merged as `49bf864c0d40f44c63352f5e1c6c5c9c478d6e79` after reconciled [CI 46659799411](https://github.com/Gladius33/SimuMonde/actions/runs/46659799411) succeeded on Linux, Windows and macOS with 73 workspace tests (Linux log count) and nine isolated profiles. Initial formatting failure corrected. The legacy-full ClinicWorld owner composes decisions, mobility, needs and an independent post-movement clinic pass over eligible arrivals regardless of LOD. Stock, abstract health, treatment count and decision deadlines are updated. The clinic configuration must agree with the decision frames; inconsistent inputs are rejected before simulation. Actual V0.4.126 service observation: three agents, one unreachable, two medicine units, initial health [40,10,40], final [60,30,40], stock 0, treated 2. One new partial mapping (254), additional evidence for 276; 0 fully verified, 73 partial, 247 unassessed. No clinical claim, persistence, complete food integration or full-world parity; current clinic candidate selection is exhaustive, not spatially optimized. No new dependency or CI configuration.

## Iteration 156 — work credit and wage settlement

PR #32 merged as `a12e7e347b623576d209603d0613b94fd0c71c95` after reconciled [CI 46660217036](https://github.com/Gladius33/SimuMonde/actions/runs/46660217036) succeeded on Linux, Windows and macOS with 75 workspace tests (Linux log count) and nine isolated profiles. Initial formatting failure corrected. Independent economy feature: accrue three-unit claims, settle according to firm liquidity, essential per-firm aid ceiling and treasury floor, wallet capacity and counter limits; east market never draws municipal aid. Work-credit and payment batch is staged before commit; invalid inputs or overflow leave the account unchanged. Six actual V0.4.126 two-period payWage observations plus atomic batch regression; 41/41 targeted historical service and payroll tests (392.370629 ms). Five new partial mappings (70, 83, 90, 125, 309), additional evidence for 8; 0 fully verified, 78 partial, 242 unassessed. The caller still owns global ledger entries, debtor identity, production, multi-agent account orchestration and persistence. Reference-only script regenerates observed food, clinic and wage examples. No new dependency or CI configuration; full parity and MVP remain unproven.

## Iteration 157 — shared payroll liquidity

PR #33 merged as `a2cc92d996237aa48594da95caf2ffbacb25ce36` after [CI 46752406786](https://github.com/Gladius33/SimuMonde/actions/runs/46752406786) succeeded on Linux, Windows and macOS with 77 workspace tests and nine isolated profiles. Initial formatting failure corrected. Atomic ordered worker claims share firm liquidity, treasury, aid ceiling and counters; malformed later claims roll back the batch. Actual V0.4.126 World.payWage observation (two farm workers, cash 2, treasury 121, aid spent 119, both wallets 0): payments 3 and 0, cash 0, treasury 120, aid spent 120, ledger sequence 2, wages paid 3, wallets [3,0], second claim 3. Rust regression matches these settlement quantities. Historical archive V0.4.126 SHA256 matched sidecar; 320/320 Node tests rerun (4425.663386 ms). Original archive was not independently rechecked in this delivery. Caller owns firm/worker keys, ordering, journal entries and cross-firm orchestration. Additional evidence for existing partial mapping 70; inventory remains 0 verified, 78 partial, 242 unassessed. Functional source lines, feature coverage and overall parity remain null. No dependency, license or performance claim.

## Iteration 158 — transactional sparse work-credit batch

PR #34 merged as `41f7f3799ecf08bfaa1f41e1f11e20ece4e9c64e` after reconciled [CI 46753023813](https://github.com/Gladius33/SimuMonde/actions/runs/46753023813) succeeded on Linux, Windows and macOS with 79 workspace tests and nine isolated profiles. Sparse ordered batch reuses the historical 1200-second Float32 accrual function; duplicate or invalid slots and invalid frames reject the entire batch before publication. Two Rust regressions demonstrate ordered outputs, unchanged untouched credits and rollback. Initial formatting failure corrected. Both original V0.4 (iteration 1) and V0.4.126 (iteration 127) archives independently matched recorded SHA256 and ZIP CRC checks during this session; historical 320/320 tests rerun (4425.663386 ms). Additional isolated evidence for partial mapping 8; inventory remains 0 verified, 78 partial, 242 unassessed. Functional source lines, feature coverage and overall parity remain null. Whole-world population ordering, production, global journal, persistence and end-to-end equivalence remain pending. No new dependency, license or benchmark claim.

## Iteration 159 — historical food purchase and targeted household aid

PR #35 merged as `4b4784c1271bc8b01d636a4267885a18745711cf` after reconciled [CI 46753451775](https://github.com/Gladius33/SimuMonde/actions/runs/46753451775) succeeded on Linux, Windows and macOS with 82 workspace tests and nine isolated profiles. Initial formatting failures corrected. Native economy-only pure planner ports V0.4.126 src/service-economy.mjs planFoodPurchase: one stock unit, purchase price, trust threshold 30, household deficit, safe-integer overflow and money conservation. Compact account adapter ports World.buyFood / foodAidNeed: hunger threshold 90 for targeted aid, shared 120 budget, treasury floor 120, household contribution, trust increment and safe journal-counter preflight; service eligibility hunger 50 and reduction 42 with floor 15 are separated from direct purchase. Actual reference observations: planner input stock 3 price 4 cash 7 wallet 1 partner 8 trust 60 gives stock 2 cash 11 wallet 0 partner 5 deficit 3; trust 29 and maximum cash reject. Reference household case with treasury 200, wallet 0, partner 1, trust 50 and hunger 95 gives aid 1, treasury 199, transfer 1, wallets [0,0], trust 52, stock 119, cash 2, sequence 3, sales 1, hunger unchanged. Three Rust tests pass. Historical test 277 (independent provider accounts and household purchase conserve money) is reproduced at the pure-function boundary, including every original assertion, and marked verified. Rows 72, 73 and 82 are partial because saved-state, world-level conservation and integrated scenarios remain open. Inventory: 1 verified, 81 partial, 238 unassessed, 320 total. Functional source lines, feature coverage and overall parity remain null. Both archive hashes and ZIP CRCs checked, historical 320/320 tests rerun (4425.663386 ms). Caller owns global journal records, real place and agent identities, queue/world composition and serialization. Compact adapter price and wallet use u16 (pure planner accepts all nonnegative safe integers); exact whole-world parity is not claimed. No new dependency, license or benchmark claim.

## Iteration 160 — wholesale procurement and scarcity pricing

PR #36 merged as `3e57ad472d271a4dd7b29586daba36e3c5ac406a` after [CI 46754464096](https://github.com/Gladius33/SimuMonde/actions/runs/46754464096) passed Linux, Windows and macOS with 84 workspace tests and nine isolated profiles. Initial rustfmt failure corrected. Port V0.4.126 src/service-economy.mjs planWholesale and World.restockMarket account quantities: one-unit price, bounded demand, supply connection, supplier cash ceiling, payroll reserve, stock-dependent retail price (4 below 20, 3 below 60, otherwise 2), and ledger sequence capacity. Actual reference planner observations: input stock 10, target 120, supplier stock 50, buyer cash 15, supplier cash 3 -> quantity 15, stock 25, supplier stock 35, cash 0, supplier cash 18; disconnected quantity 0; supplier cash MAX_SAFE-1 caps quantity at 1. Two Rust regressions passed. Test 278 is only partial: negative JS inputs are excluded by Rust unsigned types, not reproduced at a serialized input boundary. Rows 130, 193, 199 also partial: caller supplies payroll reserve, connection and closure; causal events, global ledger, worker identities and save/restore remain pending. Both historical archive hashes, ZIP CRCs and metadata independently verified (iterations 1 and 127); historical Node 320/320 (4531.712679 ms), targeted 35/35 (281.237352 ms). Inventory 1 verified, 85 partial, 234 unassessed. Other coverage metrics remain null. No dependency, license or benchmark claim.

## Iteration 161 — bounded agricultural production

PR #37 merged as `b6e90985bdbb4a38cf163125afdaec746e698802` after reconciled [CI 46754819735](https://github.com/Gladius33/SimuMonde/actions/runs/46754819735) passed Linux, Windows and macOS with 86 workspace tests and nine isolated profiles. Initial rustfmt failure corrected. Port World.produceFood and periodic production calculation from V0.4.126 src/core.mjs: reject nonfinite, negative, fractional or unsafe quantities; cap stock at 20,000 and accumulated production at MAX_SAFE; closure suppresses production; periodic output rounds and clamps to 1..300; reusable work-credit composition for farm callers. Actual reference observations: stock 19,999 + request 5 accepts 1, stock 20,000, total production 1; counter MAX_SAFE-1 + request 5 accepts 1 then 0. Two Rust regressions passed. Rows 132, 134, 138 partial only: save migration, full-world rejection, and combined cash overflow scenarios remain pending. Inventory 1 verified, 88 partial, 231 unassessed; other coverage metrics remain null. No dependency, license or benchmark claim. Historical archives and suite rechecked in this session as recorded in iteration 160.

## Iteration 162 — fair arrears settlement

PR #38 merged as `b99fb690b608437c3622d4cebf3869ea7edf00da` after [CI 46755218934](https://github.com/Gladius33/SimuMonde/actions/runs/46755218934) succeeded on Linux, Windows and macOS. Linux logs show 88 workspace tests, including `equal_shares_rotate_residuals_and_preserve_claims` and `malformed_claims_and_liquidation_do_not_mutate`, plus nine selective profiles. Account-level fair allocation, rotating residual cursor, debtor cash and wallet bounds, malformed claim rejection, liquidation exclusion. Global journal, subsidy-backed arrears, former-worker discovery and final payroll/save integration remain pending. No new historical scenario proven; inventory remains 1 verified, 88 partial, 231 unassessed. Other coverage metrics remain null. Historical archive and Node test evidence retained from prior run, not rerun here. No new dependencies or license.

## Iteration 163 — transactional collective farm production

PR #41 merged as `da688e67e9cf528d8dcce65f034b0652ad0bce34` after [CI 46755972813](https://github.com/Gladius33/SimuMonde/actions/runs/46755972813) passed on Linux, Windows and macOS. Linux logs show 87 workspace tests on the candidate based on iteration 161, including `shared_stock_ceiling_and_late_error_rollback`. The intervening wage and documentation changes were disjoint; combined main test count is not measured. Atomic sparse batch shares farm stock and production ceilings, rejecting duplicate or invalid slots without changing credit or stock. Existing historical production and work-credit evidence reused; no new differential scenario executed. Historical inventory remains 1 verified, 88 partial, 231 unassessed; other coverage metrics remain null. Whole-world production, accounting and persistence remain pending. No new dependency or license.

## Iteration 164 — clinic queue checkpoint restore

PR #39 merged as `f120b87fd499bcbf1711e2e124408d25a5030d1e` after [CI 46756147200](https://github.com/Gladius33/SimuMonde/actions/runs/46756147200) passed all three platforms. Linux logs show 89 workspace tests on the candidate. Preserves wait timestamps and reservation after restore; malformed snapshot leaves state intact. Initial formatting failure corrected. Serialization and full historical save parity remain pending.

## Iteration 165 — food queue checkpoint restore

PR #40 merged as `976725b12af98a892d96e0fe03a86d7c3a44269b` after [CI 46756151744](https://github.com/Gladius33/SimuMonde/actions/runs/46756151744) passed all three platforms. Linux logs show 89 workspace tests on the candidate. Preserves FIFO timestamps; rejects invalid slots, duplicates, negative, future or nonfinite times atomically. Initial formatting failure corrected. Intervening changes were disjoint; combined main suite not measured. No new historical differential evidence; inventory remains 1 verified, 88 partial, 231 unassessed. Other coverage metrics null. No dependencies or license added.

## Iterations 166–168 — shared economic transactions and scheduler restore

- 166: PR #42 merged as `66b4c7739e0e0ad686adaee78914e65afee61595` after CI [46756797493](https://github.com/Gladius33/SimuMonde/actions/runs/46756797493) passed Linux, Windows and macOS. Linux logs: 92 workspace tests. Work credit and payroll settle atomically across ordered workers.
- 167: PR #43 merged as `cfdc929a57fb81a7b9f3be4105770c9a18e03ff4` after CI [46756806338](https://github.com/Gladius33/SimuMonde/actions/runs/46756806338) passed all three platforms. Linux logs: 92 workspace tests. Scheduler checkpoint retains debt, rebases host clock, rejects invalid snapshots.
- 168: PR #44 merged as `a9a95d095b092706326129593911c82fa26a1f44` after CI [46756816983](https://github.com/Gladius33/SimuMonde/actions/runs/46756816983) passed all three platforms. Linux logs: 92 workspace tests. Ordered shared supplier procurement commits or rolls back atomically.

The three PRs use the same iteration-165 base and modify separate source files. Combined main test count not yet measured. Historical inventory remains 1 verified, 88 partial, 231 unassessed; no new differential scenario. No dependency or license added. P01 planning changes are not functional iterations.


## Iterations 169–171 — food accounts, occupancy checkpoints and decision batches

- 169: PR #47 merged as `cb66a1b5fc8ea4060acc7400c27d1c5a3e693874` after CI [46759589276](https://github.com/Gladius33/SimuMonde/actions/runs/46759589276) passed Linux, Windows and macOS. Food queue service uses shared paired wallets, trust, market stock and municipal aid; malformed frame or account shape is rejected before purchases. Single-market adapter; no global journal or multi-market world integration.
- 170: PR #48 merged as `3ca7e494bd460acec284ee6eef83a5334a128de7` after CI [46759594100](https://github.com/Gladius33/SimuMonde/actions/runs/46759594100) passed all three platforms. Occupancy checkpoint restores capacity and ordered queues, reconstructs the reverse index and derives counts from supplied authoritative positions. Restore scans positions for each building; no performance measurement or serialized save format claim.
- 171: PR #49 merged as `038b97402bc08bfb5c4e1b275c54923431cd36bb` after CI [46759509165](https://github.com/Gladius33/SimuMonde/actions/runs/46759509165) passed all three platforms. Ordered sparse decision batch preserves RNG order and rolls back affected slots and RNG on returned errors. Route planner must be read-only; external effects and panics are outside the rollback contract.

Each candidate was based on commit `81a7fa1525b5407cf5c794c7fd2d405664e3f62e`, modifies a separate source file, and passed 95 workspace tests in Linux logs plus nine isolated profiles. Merged in completion order (171, 170, 169). Combined main test count not yet measured. Historical inventory remains 1 verified, 88 partial, 231 unassessed; no new differential scenario executed. No dependency or license added. Full-world parity and medical product release remain pending.
