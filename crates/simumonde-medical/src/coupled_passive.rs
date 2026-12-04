//! Atomic joint progression of three synthetic passive components.
//!
//! In the explicit mode, the amount is supplied by the caller. In the
//! calculated mode, staged mechanical end states contribute to held
//! exchange volumes. Neither mode feeds exchange back into mechanics.
//!
//! The reservoir's elapsed milliseconds are the single frontier. The same
//! exact step is used by respiratory mechanics. Each inventory change is
//! one discrete transfer at the end of the step, not a flow observation.
//! There is no physiological calibration or diagnostic or therapeutic use.

use crate::arterial_reservoir::{
    ArterialReservoir, FlowMlPerS, ReservoirError, ReservoirState, ReservoirStep,
};
use crate::exchange_contract::{ExchangeDirection, ExchangeError, ExchangeStores, Nanomoles};
use crate::passive_transfer::{PassiveTransferLaw, TransferLawError, TransferProposal};
use crate::respiratory_mechanics::{
    HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveStep,
};
use crate::units::{ElapsedMs, StepMs};

/// Component missing from a requested joint demonstration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassiveCapability {
    ArterialReservoir,
    RespiratoryMechanics,
    ExchangeStores,
}

/// An unavailable capability or failed staged computation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoupledError {
    MissingCapability(PassiveCapability),
    /// Respiratory and exchange starting states have no independent clock;
    /// construction requires a reservoir on the initial frontier.
    ReservoirNotAtStart,
    Reservoir(ReservoirError),
    Mechanics(MechanicsError),
    Exchange(ExchangeError),
}

/// All inputs to one passive simulation step. A no-transfer step still
/// supplies an explicit proposal containing zero nanomoles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveInput {
    pub duration: StepMs,
    pub airway: HeldAirwayPressure,
    pub hydraulic_inflow: FlowMlPerS,
    pub transfer_direction: ExchangeDirection,
    pub transfer_amount: Nanomoles,
}

/// Held inputs and positive reference volumes for one calculated transfer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalculatedPassiveInput {
    pub duration: StepMs,
    pub airway: HeldAirwayPressure,
    pub hydraulic_inflow: FlowMlPerS,
    pub baseline_air_volume_l: f64,
    pub baseline_fluid_volume_l: f64,
}

/// Committed observations and the exact inventory proposal applied.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CalculatedPassiveStep {
    pub committed: CoupledPassiveStep,
    pub proposal: TransferProposal,
}

/// Failure to commit any part of a mechanical and calculated exchange step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculatedCoupledError {
    Coupled(CoupledError),
    InvalidBaselineVolume,
    Law(TransferLawError),
}

/// Committed component observations at the shared end frontier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledPassiveStep {
    pub elapsed: ElapsedMs,
    /// Typed entering/exiting volumes, end storage and instantaneous outflow.
    pub hydraulic: ReservoirStep,
    /// Signed volume displacement (L) and relative-flow observations (L/s).
    pub respiratory: PassiveStep,
    pub exchange: ExchangeStores,
}

/// Maximum number of exact steps in one transaction.
pub const MAX_PASSIVE_BATCH_STEPS: usize = 1024;

/// Failure to commit an entire deterministic sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PassiveBatchError {
    Empty,
    TooManySteps,
    Step { index: usize, source: CoupledError },
}

/// Owns the components together; callers cannot advance one behind its back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledPassive {
    reservoir: ArterialReservoir,
    respiratory: PassiveCompartment,
    exchange: ExchangeStores,
}

impl CoupledPassive {
    /// Construct from three explicitly supplied starting states. No
    /// absent capability is replaced with defaults or invented values.
    pub fn new(
        reservoir: Option<ArterialReservoir>,
        respiratory: Option<PassiveCompartment>,
        exchange: Option<ExchangeStores>,
    ) -> Result<Self, CoupledError> {
        let reservoir = reservoir.ok_or(CoupledError::MissingCapability(
            PassiveCapability::ArterialReservoir,
        ))?;
        let respiratory = respiratory.ok_or(CoupledError::MissingCapability(
            PassiveCapability::RespiratoryMechanics,
        ))?;
        let exchange = exchange.ok_or(CoupledError::MissingCapability(
            PassiveCapability::ExchangeStores,
        ))?;
        if reservoir.state().elapsed != ElapsedMs::ZERO {
            return Err(CoupledError::ReservoirNotAtStart);
        }
        Ok(Self {
            reservoir,
            respiratory,
            exchange,
        })
    }

    pub(crate) const fn checkpoint_parts(
        &self,
    ) -> (ArterialReservoir, PassiveCompartment, ExchangeStores) {
        (self.reservoir, self.respiratory, self.exchange)
    }

    pub(crate) const fn from_checkpoint_parts(
        reservoir: ArterialReservoir,
        respiratory: PassiveCompartment,
        exchange: ExchangeStores,
    ) -> Self {
        Self {
            reservoir,
            respiratory,
            exchange,
        }
    }

    /// Return the current hydraulic state, including the shared frontier.
    #[must_use]
    pub const fn hydraulic_state(&self) -> ReservoirState {
        self.reservoir.state()
    }

    /// Return respiratory volume excursion in L.
    #[must_use]
    pub const fn respiratory_volume_excursion_l(&self) -> f64 {
        self.respiratory.volume_excursion_l()
    }

    /// Return the exact current transfer inventories.
    #[must_use]
    pub const fn exchange_stores(&self) -> ExchangeStores {
        self.exchange
    }

    /// Advance a bounded sequence atomically and return its ordered observations.
    ///
    /// The zero-based failure position is retained for deterministic retry.
    /// No state or partial trace is published on failure.
    pub fn advance_batch(
        &mut self,
        inputs: &[PassiveInput],
    ) -> Result<Vec<CoupledPassiveStep>, PassiveBatchError> {
        if inputs.is_empty() {
            return Err(PassiveBatchError::Empty);
        }
        if inputs.len() > MAX_PASSIVE_BATCH_STEPS {
            return Err(PassiveBatchError::TooManySteps);
        }
        let mut state = *self;
        let mut observations = Vec::with_capacity(inputs.len());
        for (index, input) in inputs.iter().enumerate() {
            let frame = state
                .advance(*input)
                .map_err(|source| PassiveBatchError::Step { index, source })?;
            observations.push(frame);
        }
        *self = state;
        Ok(observations)
    }

    /// Stage all three changes and publish only once every result is valid.
    pub fn advance(&mut self, input: PassiveInput) -> Result<CoupledPassiveStep, CoupledError> {
        let mut next = *self;
        let (hydraulic, respiratory) =
            next.stage_mechanics(input.duration, input.airway, input.hydraulic_inflow)?;
        let frame = next.apply_transfer(
            hydraulic,
            respiratory,
            input.transfer_direction,
            input.transfer_amount,
        )?;
        *self = next;
        Ok(frame)
    }

    /// Stage mechanics then calculate and commit one inventory transfer.
    ///
    /// The law holds both mechanical *end* volumes fixed during analytical
    /// exchange. This is an operator-splitting approximation, not the
    /// continuously coupled trajectory, and subdivision need not give the
    /// same result. Baseline volumes and the law are external inputs, not
    /// persistent state. There is no physiological calibration or clinical use.
    pub fn advance_with_transfer_law(
        &mut self,
        input: CalculatedPassiveInput,
        law: PassiveTransferLaw,
    ) -> Result<CalculatedPassiveStep, CalculatedCoupledError> {
        let mut next = *self;
        let (hydraulic, respiratory) = next
            .stage_mechanics(input.duration, input.airway, input.hydraulic_inflow)
            .map_err(CalculatedCoupledError::Coupled)?;
        if ![input.baseline_air_volume_l, input.baseline_fluid_volume_l]
            .into_iter()
            .all(|baseline| baseline.is_finite() && baseline > 0.0)
        {
            return Err(CalculatedCoupledError::InvalidBaselineVolume);
        }
        let air_volume_l = input.baseline_air_volume_l + respiratory.volume_excursion_l;
        let fluid_volume_l =
            input.baseline_fluid_volume_l + hydraulic.end.excess_volume.get() / 1000.0;
        let proposal = law
            .propose(next.exchange, air_volume_l, fluid_volume_l, input.duration)
            .map_err(CalculatedCoupledError::Law)?;
        let committed = next
            .apply_transfer(hydraulic, respiratory, proposal.direction, proposal.amount)
            .map_err(CalculatedCoupledError::Coupled)?;
        *self = next;
        Ok(CalculatedPassiveStep {
            committed,
            proposal,
        })
    }

    fn stage_mechanics(
        &mut self,
        duration: StepMs,
        airway: HeldAirwayPressure,
        hydraulic_inflow: FlowMlPerS,
    ) -> Result<(ReservoirStep, PassiveStep), CoupledError> {
        let hydraulic = self
            .reservoir
            .advance(duration, hydraulic_inflow)
            .map_err(CoupledError::Reservoir)?;
        let respiratory = self
            .respiratory
            .step(duration, airway)
            .map_err(CoupledError::Mechanics)?;
        Ok((hydraulic, respiratory))
    }

    fn apply_transfer(
        &mut self,
        hydraulic: ReservoirStep,
        respiratory: PassiveStep,
        direction: ExchangeDirection,
        amount: Nanomoles,
    ) -> Result<CoupledPassiveStep, CoupledError> {
        self.exchange = self
            .exchange
            .transfer(direction, amount)
            .map_err(CoupledError::Exchange)?;
        Ok(CoupledPassiveStep {
            elapsed: hydraulic.end.elapsed,
            hydraulic,
            respiratory,
            exchange: self.exchange,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arterial_reservoir::{
        ComplianceMlPerMmhg, PressureMmhg, ResistanceMmhgSPerMl, VolumeMl,
    };
    use crate::respiratory_mechanics::PassiveRc;

    fn start() -> CoupledPassive {
        let reservoir = ArterialReservoir::new(
            PressureMmhg::new(1.0).unwrap(),
            ComplianceMlPerMmhg::new(2.0).unwrap(),
            ResistanceMmhgSPerMl::new(1.0).unwrap(),
            VolumeMl::new(0.0).unwrap(),
        )
        .unwrap();
        let respiratory = PassiveCompartment::new(PassiveRc::new(2.0, 1.0).unwrap(), 0.0).unwrap();
        let exchange = ExchangeStores::new(Nanomoles::new(6), Nanomoles::new(2));
        CoupledPassive::new(Some(reservoir), Some(respiratory), Some(exchange)).unwrap()
    }

    fn input(amount: u64) -> PassiveInput {
        PassiveInput {
            duration: StepMs::from_millis(1000).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(2.0).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(1.0).unwrap(),
            transfer_direction: ExchangeDirection::AirToFluid,
            transfer_amount: Nanomoles::new(amount),
        }
    }

    #[test]
    fn exact_ordered_batch_equals_sequential_progression() {
        let inputs = [input(1), input(2), input(0)];
        let mut sequential = start();
        let mut batch = start();
        let expected = inputs.map(|value| sequential.advance(value).unwrap());
        assert_eq!(batch.advance_batch(&inputs).unwrap(), expected);
        assert_eq!(batch, sequential);
    }

    #[test]
    fn failed_last_batch_step_rolls_back_earlier_frontiers_and_retries() {
        let original = start();
        let mut system = original;
        assert_eq!(
            system.advance_batch(&[input(1), input(2), input(4)]),
            Err(PassiveBatchError::Step {
                index: 2,
                source: CoupledError::Exchange(ExchangeError::InsufficientSource),
            })
        );
        assert_eq!(system, original);
        let trace = system
            .advance_batch(&[input(1), input(2), input(3)])
            .unwrap();
        assert_eq!(trace.last().unwrap().elapsed.as_millis(), 3000);
        assert_eq!(system.exchange_stores().air(), Nanomoles::new(0));
    }

    #[test]
    fn batch_boundaries_are_explicit_and_never_advance_on_rejection() {
        let original = start();
        let mut system = original;
        assert_eq!(system.advance_batch(&[]), Err(PassiveBatchError::Empty));
        let maximum = vec![input(0); MAX_PASSIVE_BATCH_STEPS + 1];
        assert_eq!(
            system.advance_batch(&maximum),
            Err(PassiveBatchError::TooManySteps)
        );
        assert_eq!(system, original);
        let trace = system
            .advance_batch(&maximum[..MAX_PASSIVE_BATCH_STEPS])
            .unwrap();
        assert_eq!(trace.len(), MAX_PASSIVE_BATCH_STEPS);
    }

    #[test]
    fn commits_all_observations_on_one_frontier() {
        let mut system = start();
        let initial_total = system.exchange_stores().total_nanomoles();
        let first = system.advance(input(3)).unwrap();
        assert_eq!(first.elapsed, ElapsedMs::from_millis(1000));
        assert_eq!(first.elapsed, first.hydraulic.end.elapsed);
        assert!(first.hydraulic.end.outflow.get() > 0.0);
        assert!(first.respiratory.volume_excursion_l > 0.0);
        assert!(
            (first.hydraulic.exited.get() + first.hydraulic.end.excess_volume.get()
                - first.hydraulic.entered.get())
            .abs()
                < 1e-14
        );
        assert_eq!(first.exchange.air().get(), 3);
        assert_eq!(first.exchange.fluid().get(), 5);
        assert_eq!(first.exchange.total_nanomoles(), initial_total);
        let second = system.advance(input(0)).unwrap();
        assert_eq!(second.elapsed, ElapsedMs::from_millis(2000));
        assert_eq!(second.exchange, first.exchange);
        assert!(second.respiratory.volume_excursion_l > first.respiratory.volume_excursion_l);
    }

    #[test]
    fn late_failed_transfer_keeps_entire_previous_frontier_and_can_retry() {
        let mut system = start();
        let before = system;
        assert_eq!(
            system.advance(input(7)),
            Err(CoupledError::Exchange(ExchangeError::InsufficientSource))
        );
        assert_eq!(system, before);
        let result = system.advance(input(6)).unwrap();
        let mut expected = before;
        assert_eq!(result, expected.advance(input(6)).unwrap());
        assert_eq!(system, expected);
    }

    #[test]
    fn unsupported_capability_or_used_reservoir_fails_explicitly() {
        let model = start();
        let reservoir = Some(model.reservoir);
        let respiratory = Some(model.respiratory);
        let exchange = Some(model.exchange);
        for (r, p, e, missing) in [
            (
                None,
                respiratory,
                exchange,
                PassiveCapability::ArterialReservoir,
            ),
            (
                reservoir,
                None,
                exchange,
                PassiveCapability::RespiratoryMechanics,
            ),
            (
                reservoir,
                respiratory,
                None,
                PassiveCapability::ExchangeStores,
            ),
        ] {
            assert_eq!(
                CoupledPassive::new(r, p, e),
                Err(CoupledError::MissingCapability(missing))
            );
        }
        let mut started = model.reservoir;
        let input = input(0);
        started
            .advance(input.duration, input.hydraulic_inflow)
            .unwrap();
        assert_eq!(
            CoupledPassive::new(Some(started), respiratory, exchange),
            Err(CoupledError::ReservoirNotAtStart)
        );
    }

    fn calculated_input(pressure: f64, inflow: f64) -> CalculatedPassiveInput {
        CalculatedPassiveInput {
            duration: StepMs::from_millis(1000).unwrap(),
            airway: HeldAirwayPressure::from_cmh2o(pressure).unwrap(),
            hydraulic_inflow: FlowMlPerS::new(inflow).unwrap(),
            baseline_air_volume_l: 1.0,
            baseline_fluid_volume_l: 1.0,
        }
    }

    #[test]
    fn calculated_proposal_depends_on_both_mechanical_end_volumes() {
        let law = PassiveTransferLaw::from_conductance(10.0).unwrap();
        let mut reference = start();
        reference.exchange = ExchangeStores::new(Nanomoles::new(100), Nanomoles::new(0));
        let mut expanded_air = reference;
        let mut expanded_fluid = reference;
        let initial_inventory = reference.exchange_stores();
        let still = reference
            .advance_with_transfer_law(calculated_input(0.0, 0.0), law)
            .unwrap();
        let air = expanded_air
            .advance_with_transfer_law(calculated_input(2.0, 0.0), law)
            .unwrap();
        let fluid = expanded_fluid
            .advance_with_transfer_law(calculated_input(0.0, 1000.0), law)
            .unwrap();
        assert_eq!(still.proposal.amount.get(), 49);
        assert!(air.proposal.amount.get() < still.proposal.amount.get());
        assert!(fluid.proposal.amount.get() > still.proposal.amount.get());
        for frame in [still, air, fluid] {
            assert_eq!(frame.proposal.direction, ExchangeDirection::AirToFluid);
            assert_eq!(frame.committed.elapsed.as_millis(), 1000);
            let expected = initial_inventory
                .transfer(frame.proposal.direction, frame.proposal.amount)
                .unwrap();
            assert_eq!(frame.committed.exchange, expected);
            assert_eq!(frame.committed.exchange.total_nanomoles(), 100);
        }
    }

    #[test]
    fn inadmissible_effective_volume_rolls_back_both_staged_mechanics() {
        let law = PassiveTransferLaw::from_conductance(10.0).unwrap();
        let mut model = start();
        let before = model;
        let mut bad = calculated_input(-4.0, 10.0);
        assert_eq!(
            model.advance_with_transfer_law(bad, law),
            Err(CalculatedCoupledError::Law(TransferLawError::InvalidVolume))
        );
        assert_eq!(model, before);
        bad.baseline_air_volume_l = f64::INFINITY;
        assert_eq!(
            model.advance_with_transfer_law(bad, law),
            Err(CalculatedCoupledError::InvalidBaselineVolume)
        );
        assert_eq!(model, before);
        assert!(
            model
                .advance_with_transfer_law(calculated_input(2.0, 10.0), law)
                .is_ok()
        );
    }
}
