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
