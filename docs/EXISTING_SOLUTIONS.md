# Existing solutions / Étude de l'existant

Initial screening 2026-11-30. These are candidates, not selected dependencies or verified comparative benchmark winners. Official project sources consulted; audit exact pinned versions and all transitive code, models, data and assets before use.

| Candidate | Scope | Upstream stated license | Initial evaluation |
|---|---|---|---|
| [Rapier](https://rapier.rs/docs/) | Rust rigid-body physics | Apache-2.0 | Native crate; evaluate determinism and performance, not a soft-tissue solver. |
| [Pulse](https://pulse.kitware.com/_about_pulse.html) | Human physiology | Apache-2.0 | Compare validated scenarios and numerical fidelity; C++ wrapper / co-simulation / lawful port. |
| [BioGears](https://github.com/BioGearsEngine/core) | Physiology | Apache-2.0 | Compare against Pulse and published validation; no automatic adoption. |
| [SOFA](https://github.com/sofa-framework/sofa) | FEM, biomechanics and surgery | LGPL-2.1-or-later (core; plugins vary) | Evaluate separate adapter, license obligations and performance. |
| [OpenSim](https://github.com/opensim-org/opensim-core) | Musculoskeletal biomechanics | Apache-2.0 | Validation reference or adapter. |
| [Eclipse SUMO](https://github.com/eclipse-sumo/sumo) | Traffic and mobility | EPL-2.0 with GPL secondary option | Compare route/traffic models, investigate co-simulation and distribution terms. |
| [Mesa](https://github.com/mesa/mesa) | Agent-based modeling | Apache-2.0 | Reference for behavior and scale; Python runtime not mandatory. |
| [FMI 3.0.2](https://fmi-standard.org/docs/3.0.2/) | Model exchange and co-simulation | Standard, not a runtime dependency | Assess per-component interoperability needs. |

## Required future dossiers

For every domain, survey maintained open-source and commercial alternatives and scientific models (including economics, social, territorial, agriculture/environment, security, military and justice before each implementation). Record exact versions, functional scope, fidelity, evidence, benchmark workload, measured CPU/RAM/time, portability, integration options, maintenance, security, license and data rights, commercial redistribution, and decision. No copied or translated code when rights do not permit it. Use independent implementation from lawful specifications if appropriate. Prefer reuse when sufficient, demonstrate any claimed improvement. No licenses or dependencies approved by this initial survey.

## P01 medical candidate register — 2026-12-01

Preliminary screening only. No package/model selected and no comparative benchmark performed. Exact version, publication, validation scope, direct/transitive code/data/asset licenses, commercial rights, security/maintenance, portability, scientific limitations, reproducible CPU/RAM/time workload and integration ADR must be established per candidate before use. Versions below are observed releases, not claims of latest upstream versions. Unknowns block adoption, not research.

| Candidate | Evaluation purpose | Evidence or open audit |
|---|---|---|
| [Pulse](https://pulse.kitware.com/version.html) / [source](https://gitlab.kitware.com/physiology/engine) | Whole-body mechanistic reference, adapter or independent implementation comparison | 4.4.0 publicly documented; [release announcement](https://www.kitware.com/pulse-v4-4-0-release/). Audit pinned code/models and evidence by scenario; no benchmark yet. |
| [BioGears](https://www.biogearsengine.com/) / [source](https://github.com/BioGearsEngine/core) | Alternate whole-body engine | Upstream states Apache-2.0; exact release, model rights and maintenance pending. Pulse originated from BioGears; not independent scientific evidence by itself. |
| [HumMod](https://www.hummod.org/) | Integrated physiology comparison | Site states exclusive licensing to HC Simulation LLC; no reuse permission assumed. Version and rights pending. |
| [Physiome Model Repository](https://models.physiomeproject.org/) / [CellML](https://www.cellml.org/) / [OpenCOR](https://opencor.ws/) | Published models, exchange, executable comparison | PMR supports model retrieval/reuse; inspect per-model curation, publication, license, parameters and validity; specification/runtime versions pending. |
| [SBML](https://sbml.org/) / [BioModels](https://www.ebi.ac.uk/biomodels/) | Biochemical network exchange and model provenance | Audit specification level/version and per-model terms, validation and numerical semantics. |
| [SUNDIALS](https://computing.llnl.gov/projects/sundials/sundials-software) | ODE/DAE/stiff solvers and sensitivity | Official download page lists KINSOL 7.9.0 dated 2026-09-03 and BSD licensing; exact required components, versions, dependencies and comparative tests pending. |
| Rust solver candidates (e.g. [diffsol](https://github.com/martinjrobins/diffsol)) | Native numerical backend | Candidate only; verify exact versions, stiff/DAE capability, tolerances, license and performance. |
| [SOFA](https://github.com/sofa-framework/sofa), [OpenSim](https://github.com/opensim-org/opensim-core) | Tissue mechanics and musculoskeletal dynamics | Extend initial screening with pinned plugins/models, validation and rights. |
| [SimVascular](https://simvascular.github.io/), [FEBio](https://febio.org/) | Vascular flow, tissue and finite-element biomechanics | Candidate only; inspect release, licensing including modules and clinical data, fidelity and cost. |
| [PhysioNet](https://physionet.org/) | Physiological measurement and signal comparison | Dataset-level permissions, credentialing, privacy, cohort applicability and provenance mandatory. |
| [FMA](https://si.washington.edu/projects/fma), [Uberon](https://obophenotype.github.io/uberon/), [Terminologia Anatomica](https://fipat.library.dal.ca/) | Stable anatomical nomenclature and mapping | Verify exact ontology/terminology versions, redistribution and derivative rights separately. |
| [BodyParts3D](https://lifesciencedb.jp/bp3d/), [Z-Anatomy](https://www.z-anatomy.com/), [Visible Human Project](https://www.nlm.nih.gov/research/visible/visible_human.html) | Optional geometry/atlas | No asset imported; verify each version, attribution, source dataset and derivative/redistribution rights. |
| [CAE HPS](https://www.caehealthcare.com/eng/patient-simulators/hps-human-patient-simulator/) and other commercial training/surgical simulators | Product/workflow and fidelity comparison | Vendor describes coupled physiology and monitors; no independent performance/fidelity claim. Survey competing vendors, SDK access, contractual use and measured equivalent workloads. |
| [FMI](https://fmi-standard.org/docs/3.0.2/) | Optional co-simulation and exchange | Audit model/FMU licenses, state transfer, events, error handling and numerical coupling. |
| [Arma 3 Extensions](https://community.bistudio.com/wiki/Extensions), [callExtension](https://community.bistudio.com/wiki/callExtension), [arma-rs](https://github.com/BrettMayson/arma-rs), [ACE3](https://github.com/acemod/ACE3), [KAT Medical](https://github.com/KAT-Advanced-Medical/KAM) | Optional fictional clinical test adapter | Evaluate exact versions, DLL/SO support, ABI, PBO/SQF, multiplayer authority, deduplication, BattlEye approval and single state ownership. [Bohemia licenses](https://www.bohemia.net/en/licenses) and [monetization FAQ](https://portal.bohemia.net/monetization/faq) indicate noncommercial restrictions; no professional/commercial rights assumed. Separate written permission where necessary. |

All unverified candidates remain in the audit backlog. Review source publications and reference scenarios; compare like-for-like model fidelity and workloads. No model or library adopted by this document.

