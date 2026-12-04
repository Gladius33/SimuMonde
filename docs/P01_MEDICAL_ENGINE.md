# P01 — Universal human-body simulation engine / Moteur universel du corps humain

Owner requirements, 2026-12-01. Architectural target and backlog, not implementation or medical validation. M01–M07 retain their historical migration criteria. The owner clarification of 2026-12-03 permits P01 development on the independently verified neutral Rust baseline at iteration 493 without waiting for historical parity. P01 is part of SimuMonde, not a separate project. Preserve the reference prototype and its tests; reuse generic Rust components where justified. The technical first release is intentionally bounded; the long-term ambition is progressively a scientific anatomical, physiological, pathophysiological, biomechanical and pharmacological engine for medical, surgical, nursing and emergency-care education, virtual patients, in-silico research and independent SDK distribution. Intended uses are goals, not established suitability.

## Architecture and scientific contracts

- Independent headless, selectively compiled Rust domain; no mandatory graphics, game, GPU, AI, network, unrelated domain or geometry dataset. Shared time, RNG, stable identifiers and event contracts only as necessary. External C/C++/Fortran, WASM or FMI adapters optional and isolated after ADR. Never assume a stable Rust ABI.
- Historical health/hunger/energy 0–100 remain only for legacy compatibility. Scientific source of truth is dimensional biological and physical state; symptoms and synthetic scores are derived, interventions change mechanisms. Optional legacy bridge; no clinical fidelity claim for the historical clinic.
- Separate anatomical hierarchy (organism, regions, cavities, organs/substructures, tissues, cells/molecules as justified), spatial/geometry, vascular (arterial, venous, microvascular), neural, physiological interaction and causal graphs. Lymphatic and musculoskeletal structures; stable IDs; physical, geometric, metabolic and functional properties. Investigate FMA, Uberon, Terminologia Anatomica, BodyParts3D, Z-Anatomy and Visible Human; verify version-specific data rights. Optional geometry packages, never required by headless model.
- Mechanistic ODE/DAE, compartment models, fluid circulation, diffusion/transport, biochemical kinetics, thermodynamics, feedback/control, calibrated probability and tissue mechanics where evidence warrants. Compensation, limits and decompensation emerge from coupled mechanisms; avoid hardwired symptom scripts and unexplained clipping. No mandatory ML.
- Independent testable system contracts with explicit exchanged quantities: cardiovascular, respiratory, central/peripheral/autonomic nervous, renal/urinary, hepatic, digestive, endocrine, immune, lymphatic, hematologic, hemostasis/coagulation, musculoskeletal, skin, reproductive, pregnancy/fetal physiology, energy metabolism, fluid/electrolyte/acid-base balance, thermoregulation, cellular physiology, inflammation, tissue repair, healing and aging.
- Individual patient initialization and stabilization: chronological/biological age, sex-related physiology, anthropometry, body composition/morphology, fitness, nutrition/hydration, medical/surgical history, diseases, medications, allergies, genetics where supported, renal/hepatic function, anatomy variants, hormones, pregnancy, physiological reserves and intra/interindividual variability. Pediatric, adult and geriatric models require evidence, not arbitrary scaled adult coefficients. Missing data and validity bounds explicit.
- Multimorbidity: simultaneous acute/chronic disease, infection, cardiovascular/respiratory/neurologic/endocrine/metabolic disorders, organ failure, immune/congenital disease, clinical trauma, postoperative complications and multiorgan failure; local-to-systemic causal propagation and interactions with treatment/environment. Clinical fictional scenarios only; no optimization of inflicted injury or weapon effectiveness.

## Fidelity and numerical infrastructure

| Level | Target |
|---|---|
| L0 | Historical abstract population representation, separate from scientific state |
| L1 | Integrated whole-body physiology |
| L2 | Detailed physiological systems |
| L3 | Anatomical organs/compartments |
| L4 | Tissue, microcirculation and detailed biomechanics |
| L5 | Targeted cellular, molecular and biochemical mechanisms |

Different levels may coexist within one patient. Transitions conserve relevant mass, substances, energy, pathology, treatment state and causal history; no artificial recovery or lost critical information. Fixed/adaptive steps, multirate methods, fast/slow mechanisms, events/discontinuities, stiff equations, explicit/implicit coupling as justified. Typed units/dimensions and explicit clinical conversions; tolerance budgets, convergence and stability tests, conservation, positivity, nonphysical-state detection and explicit numerical errors. No arbitrary suppression of divergence. Compare SUNDIALS, Rust solvers and FMI before adoption. CPU-only baseline, optional acceleration, bounded compact data and reused allocations, parallel independent patients, justified internal parallelism, measured CPU/RAM/time with reproducible workloads and documented fidelity.

## Interventions, observations and research

- PK/PD, PBPK when useful, ADME, drug interactions and variability, renal/hepatic impairment, toxicology, administration, respiratory/circulatory support, surgery and simulated devices. Effects depend on modeled state and evidence; no therapeutic recommendations for real people.
- Separate hidden physiological state from practitioner-visible observations: clinical exam, auscultation, palpation, vitals, ECG, SpO2, capnography, blood gases, labs, neurological exam, ultrasound, X-ray, CT, MRI, monitors, infusion pumps and ventilators. Distinguish derived, synthetic approximations and unavailable outputs. Include measurement noise, uncertainty, instrument limits and delays. Do not expose hidden truth automatically.
- Causal trace: initial event, anatomical structure, modified variables, responsible model/version, interactions, interventions, compensation, complications and uncertainty. Debriefing and debugging; numerical association is not proof of scientific causation.
- Versioned model dossier independent of software version: ID, purpose, equations, variables, parameters/units, initial/boundary conditions, assumptions, bibliographic citations, validity domain/population, data provenance and rights, uncertainty, numerical verification, experimental comparison, known limitations and scientific dependencies. Study CellML/SBML/FMI import/export.
- Future research interfaces: virtual cohorts, fixed seeds and version manifests, sensitivity, uncertainty quantification, parameter calibration/estimation, alternative models, Monte Carlo, experimental comparisons, batch scenarios, scientific export. Do not claim replacement of clinical trials or predictive validity without evidence.

## Backlog and dependencies

All work packages are planned, with evidence gates. Split into independent functional PRs where possible; parallelize only compatible work. Before implementing each component complete its dated existing-solutions dossier and interface ADR; selection depends on licensing and measured accuracy/performance, not popularity.

| WP | Deliverable | Prerequisite and acceptance |
|---|---|---|
| P01-A | Candidate audits, intended-use specification, model dossier schema, units/numerics ADR | Verified neutral baseline before implementation; exact versions, licenses/models/data, reproducible comparative workloads |
| P01-B | Patient state, stable anatomy IDs, typed quantities, checkpoint/seed, initialization | A; separate legacy bridge; invalid state rejected, independent build |
| P01-C | Cardiovascular and respiratory models, anatomy compartments, compensation | B; independent equation verification, coupling conservation and convergence |
| P01-D | Coupled adult scenario, interventions, observation/vitals and causal trace | C; evolving fictional scenario, no hidden-state leak, deterministic replay |
| P01-E | Standalone test interface, Rust SDK, save/replay, benchmarks, packaging | D; CPU-only, modular build CI, reproducible numerical/functional tests, limits, SBOM, rights |
| P01-F | Optional Arma 3 experimental adapter | E usable; separate adapter, independent standalone path, rights and multiplayer tests |
| P01-G | Additional organ systems, pathologies, multimorbidity, PK/PD, populations | A–E; component-specific evidence, progressive releases |
| P01-H | Adaptive multiscale fidelity, biomechanics, high-resolution anatomy, research cohorts | Relevant G models; conservative transitions, calibration/uncertainty, performance evidence |

### First vertical technical release

The [current standalone demonstrator scope](P01_TECHNICAL_SCOPE.md) records
what is implemented and explicitly distinguishes it from this target.

Initialized/stabilized adult; coupled cardiovascular-respiratory physiology and anatomical compartments; time evolution and compensation; at least one evolving fictional clinical scenario, interventions supported by model; computed vitals; documented Rust API; standalone test interface; save/replay; functional/numerical tests, reproducible CPU/RAM benchmarks and documented limitations. No claim to cover the whole body. Technical distribution separate from clinical validity, professional suitability and regulatory compliance. Formal clinical validation and independent professional review are not prerequisites for this first technical release (owner decision 2026-12-01); they may follow according to intended use. Numerical/scientific documentary/software verification remains required.

### Optional Arma 3 adapter

First optional graphical experimentation environment, not part of medical core or release dependency. Investigate callExtension, arma-rs, 64-bit Windows DLL and Linux SO where supported, SQF/PBO packaging, stable patient/entity mapping, clock synchronization, medical observation UI, intervention/event transfer, symptoms and functional limitations, save/replay, server-authoritative multiplayer and event deduplication. Evaluate ACE3 and KAT Medical; exactly one physiological state owner. Do not invent anatomy precision absent from game events. Fictional clinical scenarios only, no injury/weapon optimization. Test autonomously without game. Check BattlEye extension approval and Bohemia professional/commercial permissions before distribution or professional use. See existing-solutions dossier. No adapter or commercial rights asserted.

## Evidence and coverage

See [P01_COVERAGE.tsv](P01_COVERAGE.tsv). Planned, implemented, functionally tested, numerically verified, scientifically compared, clinically validated, technically distributable, suitable for specified professional use and regulatory status are independent evidence fields. Each change records model version, exact source and tests, CI SHA, reference dataset, applicability and limits; unknown stays unknown. No fictional benchmark, validation or completeness claim. Documentation alone does not increment the functional iteration counter. No new license without owner approval.

### Three equal stores (fictional tracer)

`simumonde-medical passive-three-store 1000 0.6931471805599453 48 0 0`
advances a conservative, linear, nonreacting tracer through three equal
well-mixed stores. From left to right, the result is 29, 14, and 5
arbitrary units (within floating-point rounding); the total remains 48.
Supply a positive integer duration in milliseconds, an equal nonnegative
exchange rate per second on both adjacent connections, and three
nonnegative initial amounts. The outer stores are not directly connected.
The model is not connected to the coupled physiology prototype and does
not imply oxygen saturation, drug transport, or clinical use.

### Closed liquid loop (fictional)

`simumonde-medical closed-loop-run 0 80 1000 0.6931471805599453 0 1000 0 0.6931471805599453`
executes two held steps. The first sends stock from B to A, the second
from A to B. The three committed boundaries are 0/80, 40/40, and 20/60
arbitrary units, within floating-point rounding; the total remains 80.
Give two starting amounts followed by one to 128 triples of duration
(milliseconds), drive rate (per second), and return rate (per second).
The total duration is bounded at 86,400,000 simulation milliseconds.
A late invalid command produces no partial trace. The abstract closed
loop adds liquid redistribution to the fictional SDK but is not a heart,
patient circulation, pressure model or therapy.
