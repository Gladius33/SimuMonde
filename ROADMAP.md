# SimuMonde — Product and engineering roadmap / Feuille de route

Decision: 2026-11-30. Supersedes the previous monolithic G01–G20 release sequencing; historical iteration numbers are retained. This is a plan, not a claim of implemented functionality.

## 1. Non-negotiable architecture / Architecture impérative

- Rust-first, headless, renderer-independent. Minimal shared core: time, scheduling, stable entity IDs, causal events, capabilities and contracts. Domain state lives in separate crates.
- Each domain can be consumed as a library without a server or renderer. Independently selectable crates and optional Cargo dependencies; empty default feature set for the composition facade, additive features, acyclic dependency graph, no mandatory cross-domain coupling. Use edition 2024/resolver 3 where compatible with the supported toolchain.
- Compose optional bridges in separate crates (e.g. medical-physics); absent capabilities must be explicit, not silently simulated. No domain imports another unrelated domain. Shared units, coordinate/time conventions, random streams, state schemas, versioned events and deterministic scheduling rules.
- Build profiles: core-only, individual component, medical, economy, territorial, security, military, justice, full integration. Separate Cargo invocations and clean CI target directories for isolation tests; cargo tree/metadata, build logs, artifact sizes, runtime RSS and CPU demonstrate excluded domains are not compiled/linked. Cargo.lock may list unselected packages; it is not evidence that they were built. See https://doc.rust-lang.org/cargo/reference/features.html and https://doc.rust-lang.org/cargo/reference/resolver.html.
- Commercial SDK, libraries, executable/server and bindings can be released independently; no license for SimuMonde is selected without owner approval. Do not equate public source with permissive licensing.

## 2. Phase M — complete reference migration first / Portage de l'existant

M01 (G01 continuation): locate and verify original V0.4 and newest descendant V0.4.126/iteration 127 (or verified successor); audit secrets and provenance, import reference, inventory API and JSON v3, scenarios, fixtures and tests; bootstrap Cargo and CI.
M02: deterministic core, RNG, scheduler, agent storage/LOD and reference fixtures.
M03: navigation, obstacles, geography and logistics.
M04: economic accounting, firms, households, wages, fiscal policy, liquidations.
M05: behavior/AI, relationships, health and all remaining reference features.
M06: persistence and crash recovery, authoritative backend, modding, render contract, test launcher and legacy compatibility.
M07: differential parity, reproduce 320 historical tests (or map each to equivalent Rust tests; no silent omissions), benchmark CPU/RAM, audit safety and dependency isolation. The historical JavaScript baseline passed the 24 browser end-to-end scenarios under Linux Chromium on 2026-12-03. Porting or explicitly mapping those scenarios to the Rust product remains pending. Reference JS frozen except instrumentation. Migration gate requires demonstrated parity or explicitly approved deviations; no new domain release declared beforehand.

## 3. Phase P — sequential commercially usable domain releases

Owner directive 2026-12-01: medical P01 first after the existing migration gate; refine the remaining sequence with benchmark/customer evidence. Finish one bounded, technically qualified product before expanding into the next. Cross-cutting improvements are allowed when they unblock the active product; optional modules are never required solely to satisfy the global roadmap.

Owner clarification 2026-12-03: start standalone P01 on the independently verified neutral Rust baseline at iteration 493. Historical migration and compatibility criteria remain open and tracked; their completion is not required to start P01. This does not change validation counts, module order after P01, or the release criteria.

| Release | Domain | Minimal scope and optional composition |
|---|---|---|
| P01 | Medical simulation | physiology, anatomy, clinical scenarios, pathophysiology and interventions; optional trauma/biomechanics, thermodynamics, pharmacology, surgery, physics, medical event replay. No military/security/economy dependency. Start with a defined simulation use case and explicit limitations, not a claim to model every human condition. Initial release is technical, without a requirement for prior clinical validation. |
| P02 | Economic simulation | firms, households, finance, fiscal policy, markets, resources; optional society, logistics, territory. |
| P03 | Territorial and mobility | geography, routing, traffic, infrastructure, logistics, resource flows; optional climate, economy. |
| P04 | Social and demographic | population, relationships, institutions, behavior, migration; optional economics/health. |
| P05 | Agriculture/environment | resources, climate, production, environmental processes; optional geography and trade. |
| P06 | Security | public/private institutions, prevention, incident management, public trust, lawful investigations, infrastructure and cyber resilience; optional geography, society, justice. |
| P07 | Military | defense institutions, personnel, training, readiness, logistics, budgets and aggregate fictional conflict consequences; separate from policing and domestic security; optional geography, economy, medical. |
| P08 | Justice and governance | due process, institutional authority, courts, public administration; optional society, security. |
| P09 | Full world integration | tested cross-domain bridges, multi-domain orchestration, unified save compatibility and renderer-independent full simulation. |

P01 is the first planned domain after M01–M07, as detailed in [P01 medical engine requirements](docs/P01_MEDICAL_ENGINE.md) and [coverage matrix](docs/P01_COVERAGE.tsv). Its first vertical release is an initialized adult with coupled cardiovascular-respiratory physiology, a fictional evolving clinical scenario, interventions and computed observations, standalone SDK/test interface, replay, numerical tests and benchmarks. Arma 3 is an optional later experimental adapter only. The universal human-body scope is a progressive target, not a first-release claim. Other domain sequencing remains subject to planning decisions. Generic physics/math/thermodynamics may themselves be independently released when they pass the same gates. No unrelated domain is required for a domain SDK. Each release has its own version, changelog, dependency manifest and support scope; partial product release does not disable ongoing development.

### P01 — Predictive research goal / Cap de recherche prédictive

**Finalité scientifique :** bâtir un organisme humain numérique où les mécanismes physiologiques interagissent. Partir d'observations réelles pour établir les modèles, puis se servir de ces modèles pour formuler des prédictions nouvelles et réfutables. Le moteur calcule la trajectoire à partir d'un état initial et de perturbations ; il ne rejoue pas un catalogue de réponses écrites à l'avance.

**J0 : cartographier avant d’étendre le moteur.** L’[inventaire anatomique et plan des couplages](docs/P01_CARTOGRAPHIE_ORGANISME.md) sépare systèmes, organes et tissus des groupes physiologiques et de leurs alliances, et suit les variations saines selon l’âge avant les perturbations pathologiques.

Voir aussi le [cap scientifique, le réemploi et les pistes de collaboration](docs/P01_CAP_SCIENTIFIQUE_ET_REUTILISATION.md).

**Jalon de recherche : prédire d'abord, confronter ensuite.** Commencer par une interaction bornée (respiration et circulation). Avant de connaître le résultat de comparaison, consigner la révision du moteur, les conditions, les observables, la prédiction, les seuils et le protocole. Confronter la prédiction à une mesure indépendante non utilisée pour régler le modèle, sans ajustement après coup. Consigner aussi les échecs et les limites ; tout ajustement ouvre une nouvelle évaluation. Les essais fictifs et les oracles numériques vérifient le logiciel mais ne démontrent pas ce pouvoir prédictif.

À terme, si les preuves le permettent dans un usage défini, utiliser la simulation pour proposer des hypothèses et aider à prioriser des candidats à étudier avant les essais chez l'humain. Le simulateur ne remplace pas une phase d'essai clinique, ne suffit pas à écarter un traitement et ne guide pas les soins. Ce cap de recherche ne change ni les critères ni le compteur de la V1 technique.

## 4. Gate before any new domain/component: survey -> decision -> proof

Record a dated ADR and evaluation dossier before implementation: existing open-source and commercial alternatives, scientific literature and standards, version/commit and provenance; functional coverage and model fidelity; validation datasets/uncertainty; reproducible CPU/RAM/latency/throughput and portability benchmarks; maintenance/security; direct and transitive licenses, data/assets/model rights, patents and commercial redistribution implications; integration effort and orchestration compatibility. No invented measurements.
Decision choices: reuse/integrate; wrap/adapt; port if authorized; independent clean implementation from lawful public specifications; innovate only when evidence shows a gap or better results. No translation of incompatible copyrighted code. Compare equivalent fidelity/workloads, not just speed. No third-party adoption until license review and benchmark gates pass. Initial candidate inventory: docs/EXISTING_SOLUTIONS.md.

## 5. Per-component interface ADR: API and/or ABI

Default: typed native Rust API, semver and documented contracts; no guaranteed stable Rust binary ABI. Choose external boundary only when justified: versioned C ABI (extern C, repr(C), opaque handles, explicit allocator ownership, error codes, panic containment, thread safety, sizes/version negotiation, no Rust-layout objects across boundary); remote API (versioned schemas, authentication, rate limits, batching); isolated WASM/WIT plugins; FMI 3.x/FMU co-simulation where needed; shared memory only with explicit synchronization and proven performance need. C++ providers may require thin C shim or isolated process. ABI compatibility tests using independent clients on supported OS/architectures, header generation and layout checks. Model time/units, step/replay/checkpoint, tolerances, ownership and failure behavior in each contract. Prefer coarse-grained/batched data transfer. Do not force network calls inside numerical hot loops. Reference: https://doc.rust-lang.org/reference/items/external-blocks.html and https://fmi-standard.org/docs/3.0.2/.

## 6. Per-domain technical release gate / Critères de livraison technique

- Defined use cases and explicit non-goals; working SDK/executable with example integration; independent build and composition CI, supported OS/architecture matrix, deterministic replay or documented numerical tolerance, regressions and fault tests.
- Numerical and functional verification: reproducible scenarios, reference comparisons where available, documented assumptions, uncertainty/error bounds where established, and explicit model limitations. Do not equate numerical correctness with clinical validity.
- Owner decision 2026-12-01 — P01: formal medical/clinical validation and independent healthcare-professional review are **not prerequisites for the initial technical release**. They may follow release if justified by a commercial or intended-use requirement. Release documentation must state the actual evidence and limitations; no claim of clinically validated training, diagnosis, treatment, or regulatory suitability without the corresponding evidence and assessment.
- Décision du propriétaire du 01/12/2026 — P01 : la validation médicale ou clinique formelle et la revue par des professionnels de santé ne conditionnent pas la première release technique. Elles pourront être réalisées après livraison si un besoin commercial ou un usage le justifie. Les tests fonctionnels, numériques, de reproductibilité et de sécurité restent exigés ; aucune allégation clinique ou réglementaire non démontrée.
- Benchmarks on CPU-only baseline and realistic workloads; target budgets defined per component, no fabricated speedups. Security review, SBOM, notices, license compatibility, release provenance/checksums, versioned docs/API/ABI, customer installation and support, upgrade/rollback.
- Technical release, commercial rights and validation for a specific intended use are separate gates; the owner must decide licensing/business terms. Domain release does not imply full-platform MVP.
- Continue implementation at the cadence agreed with the owner until the full release criteria, including applicable browser validation, are met. Increment historical iteration counter only for real verified development deliveries, not planning edits.

## 7. Current status / État réel

G01 open; historical Node suite reported 320/320, Rust parity not yet demonstrated. No claim that proposed components, feature flags, external integrations, or commercial releases exist. Military and security remain separate domains; lawful authority, civilian protection and institutional accountability are explicit model constraints. Documentation in French and English; technical identifiers remain English.
