# SimuMonde

A renderer-independent, deterministic world simulation engine under migration to Rust.

## Status / État

The existing JavaScript prototype V0.4.126 (iteration 127) is the migration reference, not the new runtime. Its complete 320-test suite was rerun successfully on 2026-11-30 in a Linux validation environment. The JavaScript reference also passed all 24 browser scenarios under Linux Chromium. Rust parity and equivalent Rust browser validation remain pending. No completed Rust engine is claimed.

Le prototype JavaScript V0.4.126 (itération 127) sert de référence de migration. La suite historique de 320 tests a été réexécutée avec succès. La référence JavaScript a aussi réussi ses 24 scénarios sous Chromium Linux. La parité du moteur Rust et sa validation équivalente dans le navigateur restent à établir.

## Architecture goals / Objectifs

- Headless Rust simulation core, deterministic scheduler, compact agent storage, bounded resource consumption.
- Autonomous agents, physiology, households, economy, finance, public institutions, geography, logistics and social dynamics.
- Authoritative backend, durable transactions, JSON v3 legacy compatibility, versioned mod and rendering contracts.
- Military simulation (`simumonde-military`): defence institutions, personnel, readiness, training, command structures, logistics, budgets and aggregate conflict impacts in fictional scenarios.
- Security simulation (`simumonde-security`): public and private security institutions, prevention, incident management, public trust, investigations, infrastructure and cyber resilience.
- Justice (`simumonde-justice`): independent procedural and institutional simulation, due process, judicial decisions and accountability.

Military and security are separate domains; organizational status, authority, mission, jurisdiction and applicable rules are modeled separately. A military-status gendarmerie can have domestic policing missions. Both domains share world entities and event contracts without conflating their mandates. Civilian protection, lawful authority and consequences are explicit model constraints. No operational real-world capability or scientific validation is claimed.

## Migration

G01: import and audit the reference, initialize a Cargo workspace and CI, preserve tests and fixtures. Subsequent lots port deterministic core, agents, navigation, economy, AI, society, health, territories, persistence, network, mods and render contracts. The new military and security domains follow as separately tested modules integrated with the common core. No new functional JavaScript development; reference instrumentation only.

## Modular product strategy / Stratégie modulaire

Select only the needed Rust crates or optional features; no mandatory server, graphics or unrelated domains. After reference migration, deliver independently usable and validated domain SDKs in sequence, with P01 medical first. Each component requires an existing-solutions review and an API/ABI decision. See [ROADMAP.md](ROADMAP.md) and [initial candidate inventory](docs/EXISTING_SOLUTIONS.md).

Le portage intégral précède les versions commercialisables par domaine. Compilation sélective, étude de l'existant, validation et choix API/ABI par composant sont obligatoires.

P01 targets a progressively mechanistic universal human-body engine, independent of historical abstract health scores and of graphics. See [scientific architecture and backlog](docs/P01_MEDICAL_ENGINE.md) and [coverage matrix](docs/P01_COVERAGE.tsv). First technical release is bounded, not clinically validated by default; optional graphical adapter follows.

The repository is public; no license has yet been selected.
