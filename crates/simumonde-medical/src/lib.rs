//! Headless domain crate for fictional physiology simulation.
//!
//! The initial contract exposes capabilities, not measurements or guidance for
//! real people. The crate has no runtime or domain dependencies.

#![forbid(unsafe_code)]

/// Version of the machine-readable capability record.
pub const CAPABILITY_SCHEMA: u32 = 1;

/// Capability record used to verify that the standalone binary can run.
///
/// An empty model list means no physiological model is available. Callers must
/// not infer support for a model from the presence of the executable.
#[must_use]
pub fn capability_record() -> String {
    format!(
        "schema={}\nproduct=simumonde-medical\nintended_use=fictional-simulation\nphysiological_models=none\n",
        CAPABILITY_SCHEMA
    )
}

/// Exact simulation clock primitives.
pub mod units;

/// Fictional adult fixture and validated identifiers.
pub mod subject;

/// Fictional subject and clock snapshot contract.
pub mod fixture_state;

/// Isolated synthetic circulation arithmetic.
pub mod circulation_demo;

/// Conservative driven liquid exchange between two fictional reservoirs.
pub mod closed_hydraulic_loop;
/// Pressure-volume accounting for one isolated held passive link.
pub mod closed_passive_work;

/// Explicit command timeline for the fictional closed liquid loop.
pub mod closed_loop_timeline;
/// Stable named compartments and boundaries in the fictional exchange assembly.
pub mod fictional_compartments;
/// Boundary and grid alignment for a verified paired joint trial.
pub mod joint_fork_alignment;
/// Optional jointly held mathematical reference, separate from the sampled model.
pub mod joint_passive_reference;
/// Joule ledger for the opt-in simultaneous passive reference.
pub mod joint_passive_work;
/// Atomic composition of a closed liquid loop with inert tracer transport.
pub mod loop_exchange_assembly;
/// Exact fixed-size snapshot of the fictional liquid and tracer frontiers.
pub mod loop_exchange_checkpoint;
/// Paired reproducible execution of the fictional exchange assembly.
pub mod named_exchange_fixture;
/// Actual no-clobber file pause and restart of the bounded named fixture.
pub mod named_exchange_restart;
/// Deterministic bounded scenario for the named fictional assembly.
pub mod named_exchange_timeline;

/// Isolated synthetic ventilation arithmetic.
pub mod ventilation_demo;

/// Two independently dynamic fictional respiratory compartments.
pub mod parallel_respiration;
/// Fixture for opposing flows at a shared mathematical pressure node.
pub mod parallel_respiration_fixture;
/// Bounded arithmetic connecting committed excursions to synthetic inflow.
pub mod synthetic_air_liquid_coupling;
/// Atomic same-clock composition with an explicitly causal chosen boundary.
pub mod synthetic_cardiorespiratory;
/// Paired installed fixture demonstrating the artificial coupling.
pub mod synthetic_cardiorespiratory_fixture;
/// Strict fixed-size record for a jointly committed fictional model state.
pub mod synthetic_joint_checkpoint;
/// Numerical hydraulic budget audit for a held fictional interval.
pub mod synthetic_joint_ledger;
/// Atomic execution of a bounded sequence of held fictional inputs.
pub mod synthetic_joint_program;

/// Policy-bound snapshot and checked continuation for the joint reference.
pub mod authored_joint_checkpoint;
/// Compare two validated passive joint suffixes at the same measured times.
pub mod authored_joint_comparison;
/// Versioned, zero-return schedules for the separate joint solver.
pub mod authored_joint_passive;
/// Mechanical, caller-provided zero-time setup for the joint reference.
pub mod authored_joint_setup;
/// Authored reciprocal snapshot with exact program bytes.
pub mod authored_reciprocal_checkpoint;
/// Transactional authored mechanical and inert trials.
pub mod authored_reciprocal_inert;
/// Same-grid comparison of selected fictional inert observations.
pub mod authored_reciprocal_inert_compare;
/// Causal selected channels from an authored inert trial.
pub mod authored_reciprocal_inert_observation;
/// Verified file-backed continuation of an authored fictional joint trial.
pub mod authored_reciprocal_inert_restart;
/// Verify immutable authored prefix before evaluating a new continuation.
pub mod authored_reciprocal_prefix;
/// Bounded input for reciprocal mechanical trials.
pub mod authored_reciprocal_program;
/// Bounded deterministic refinement of complete authored reciprocal programs.
pub mod authored_reciprocal_refined;
/// Causally gates the fictional reciprocal model at committed phase boundaries.
pub mod authored_reciprocal_regulated;
/// Exact source, model and mathematical gate checkpoint.
pub mod authored_reciprocal_regulated_checkpoint;
/// File-backed continuation that revalidates the mathematical gate frontier.
pub mod authored_reciprocal_regulated_restart;
/// Save and resume an exactly verified authored prefix.
pub mod authored_reciprocal_restart;
/// Atomic execution of a complete reciprocal trial.
pub mod authored_reciprocal_runner;
/// Parser for bounded authored shared-pressure trials.
pub mod authored_shared_pressure;
/// Atomic execution of an authored shared-pressure trial.
pub mod authored_shared_pressure_run;
/// Authored discrete air-wall work verification.
pub mod authored_wall_energy;
/// Standalone fixture demonstrating a derived pressure and its sample timing.
pub mod chest_wall_closed_fixture;
/// Mechanical wall plus a separately imposed closed-loop return path.
pub mod chest_wall_closed_return;
/// Engineering fixture with explicit passive, active and net transport.
pub mod chest_wall_closed_return_fixture;
/// Atomic sealed liquid dynamics driven by a committed chest boundary.
pub mod chest_wall_closed_system;
/// Discrete work audit for an isolated held wall phase.
pub mod chest_wall_energy;
/// Two passive regions coupled by a shared compliant boundary.
pub mod chest_wall_mechanics;
/// Bounded refinement comparison for held wall and liquid phases.
pub mod chest_wall_phase_refinement;
/// Strict state record for the reciprocal engineering model.
pub mod chest_wall_reciprocal_checkpoint;
/// Installed verification of the signed occupancy feedback timing.
pub mod chest_wall_reciprocal_fixture;
/// Sampled reciprocal occupancy and pressure coupling.
pub mod chest_wall_reciprocal_pair;
/// Exact reference in the restricted symmetric fictional case.
pub mod chest_wall_reference;
/// Native comparison of determined sample sizes for the same phase.
pub mod chest_wall_resolution_fixture;
/// A closed, conservative and pressure-driven liquid pair.
pub mod closed_compliant_pair;
/// Compose the closed liquid pair and air mechanics at a shared boundary.
pub mod closed_shared_pressure;
/// Analytically initialized cyclic closed-pressure test.
pub mod closed_shared_pressure_cycle;
/// Standalone fixture for the closed common-pressure boundary.
pub mod closed_shared_pressure_fixture;
/// Combine both gross directions with a conservative old-donor update.
pub mod directional_advective_tracer;
/// Installed verification of crossing-sensitive gross volumes.
pub mod directional_advective_tracer_fixture;
/// Periodic initial states for two passively relaxing air regions.
pub mod parallel_respiration_periodic;
/// Held hydraulic chamber with explicitly applied external pressure.
pub mod pressure_driven_liquid;
/// Compare authored results with independent numerical reference values.
pub mod reciprocal_benchmark_compare;
/// Bounded versioned criteria for a fictional engineering benchmark.
pub mod reciprocal_benchmark_reference;
/// Exact checkpoint for the fictional joint trial.
pub mod reciprocal_inert_checkpoint;
/// Two verified fictional phases with a passive scalar and shared enclosure.
pub mod reciprocal_inert_fixture;
/// Atomic fictional mechanics and old-donor inert transport.
pub mod reciprocal_inert_trial;
/// Compare two exact grids for a reciprocal held phase.
pub mod reciprocal_phase_refinement;
/// Reproducible fictional comparison of an open and gated bench.
pub mod reciprocal_regulated_fixture;
/// Hysteretic policy for a fictional reciprocal bench.
pub mod reciprocal_volume_gate;
/// Selected public mathematical outputs of a regulated reciprocal trial.
pub mod regulated_reciprocal_observation;
/// Uniform causal sampling of selected committed regulated outputs.
pub mod regulated_reciprocal_sampling;
/// Exact signed simultaneous airflow decomposition.
pub mod respiratory_flow_balance;
/// Fictional passive respiratory pressure and flow mechanics.
pub mod respiratory_mechanics;
/// Explicit gauge reference and pressure-unit boundary for held mechanics.
pub mod shared_gauge_pressure;
/// Fictional shared external pressure across independent mechanical models.
pub mod shared_pressure_system;
/// Join the verified steady hydraulics and mixing at one clock.
pub mod steady_circulating_tracer;
/// Installed proof that zero net volume can still mix an inert amount.
pub mod steady_circulating_tracer_fixture;
/// Mix conservative inert tracer in two opposite, balanced held currents.
pub mod steady_inert_circulation;
/// Couple a single changing liquid connection to inert advection.
pub mod transient_advective_tracer;
/// Installed verification of the signed donor and two conserved totals.
pub mod transient_advective_tracer_fixture;

pub mod arterial_ramp_program;
/// Fictional three-element arterial load using the existing RC owner.
pub mod arterial_rcr;
/// Reproducible periodic RCR observation fixture.
pub mod arterial_rcr_fixture;
/// Periodic initial storage for two explicitly held synthetic inflows.
pub mod arterial_rcr_periodic;
/// Fictional passive arterial storage and outflow mechanics.
pub mod arterial_reservoir;
mod linear_reservoir_kernel;

/// Conserved transfer contract for fictional coupled compartments.
pub mod exchange_contract;

/// Reproducible fictional fixtures for the two independent passive models.
pub mod physical_demo;

/// Transactional coordinator for explicitly supplied passive components.
pub mod coupled_passive;

/// Bounded, scripted synthetic passive scenario and its ordered observations.
pub mod passive_scenario;

/// Bounded versioned checkpoint for the synthetic passive model.
pub mod passive_checkpoint;

/// No-overwrite file publication for a passive checkpoint.
pub mod checkpoint_file;

/// Save and resume the documented synthetic passive scenario.
pub mod scenario_restart;

/// Analytic proposal of a conserved transfer between fictional volumes.
pub mod passive_transfer;

/// Analytic conservative transport among three fictional equal stores.
pub mod passive_three_store;

/// Fictional scenario with calculated transfers linked to both mechanics.
pub mod calculated_scenario;

/// Timing for fixed-count isolated and assembled fictional workloads.
pub mod passive_bench;

/// One-step synthetic boundary adjustment on an existing authored grid.
pub mod authored_adjustment;
/// Audit that a triggered adjustment edits exactly the selected drive.
pub mod authored_adjustment_audit;
/// Standalone comparison of a bounded authored scenario and one edit.
pub mod authored_adjustment_fixture;
/// Exact versioned envelope for authored program checkpoints.
pub mod authored_checkpoint;
/// Check a fictional authored inert endpoint against an independent reference.
pub mod authored_inert_reference_terminal;
/// Transactional authored programs with explicit paired-grid refinement.
pub mod authored_inert_refined_program;
/// Exact checkpoint and prefix replay under an unchanged refinement plan.
pub mod authored_inert_refined_restart;
/// Exact integer subdivisions of a fictional held inert phase.
/// Compare consecutive feasible grids for a fictional inert phase.
pub mod authored_inert_refinement;
/// Apply one hypothetical configuration event at an authored boundary.
pub mod authored_inert_retune;
pub mod authored_inert_retune_restart;
pub mod authored_inert_subdivision;
/// Causal observation view of a bounded authored synthetic program.
pub mod authored_observe;
/// Versioned parser for bounded authored synthetic boundary programs.
pub mod authored_program;
/// Save and resume an authored boundary program with exact input binding.
pub mod authored_restart;
/// Run bounded authored boundary drives over the real passive models.
pub mod authored_runner;
/// Compare actual authored branch traces with exact pre-adjustment invariants.
pub mod authored_trace_compare;
/// Versioned trigger threshold wrapper for exact authored checkpoints.
pub mod authored_trigger_checkpoint;
/// Standalone fictional trigger exercise without clinical decision logic.
pub mod authored_trigger_fixture;
/// Restart the actual effective causal scenario from its exact prefix.
pub mod authored_trigger_restart;
/// Select a synthetic trigger on the latest committed observation only.
pub mod authored_trigger_select;
/// Paired nonclinical feedback exercise using the full coupled model.
pub mod coupled_feedback;
/// Fixed nonclinical fixture comparing two real model traces.
pub mod feedback_fixture;
/// Versioned inventory of the actual nonclinical model capabilities.
pub mod model_capabilities;
/// Bounded proportional correction for a fictional test compartment.
pub mod synthetic_feedback;
/// Numerical comparison of aligned fictional compartment traces.
pub mod synthetic_feedback_score;
/// Typed output projection of committed synthetic model observations.
pub mod synthetic_observation;
/// Bounded uniform sampling of the latest available observations.
pub mod synthetic_sampling;
/// Analytic reference and quantization budget for a fixed synthetic transfer.
pub mod transfer_audit;
