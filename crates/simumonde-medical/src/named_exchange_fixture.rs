//! Paired mathematical comparison; no patient, device or medical use.
//!
//! The branches share initial inventories and conductance. Redistributing
//! fictional liquid is the only changed input. The first interval therefore
//! isolates the effect of the drive-side volume on inert tracer exchange.

use std::{f64::consts::LN_2, fmt};

use crate::{
    closed_hydraulic_loop::{ClosedLoop, ClosedLoopError},
    exchange_contract::{ExchangeDirection, ExchangeStores, Nanomoles},
    fictional_compartments::{BOUNDARIES, BoundaryKind, CompartmentId},
    loop_exchange_assembly::{
        HeldLoopExchange, LoopExchangeAssembly, LoopExchangeError, LoopExchangeFrame,
    },
    passive_transfer::{PassiveTransferLaw, TransferLawError},
    units::StepMs,
};

#[derive(Debug)]
pub enum NamedExchangeError {
    Duration,
    Initial(ClosedLoopError),
    Law(TransferLawError),
    Static(LoopExchangeError),
    Driven(LoopExchangeError),
}

#[derive(Clone, Copy, Debug)]
pub struct NamedExchangeComparison {
    pub held_drive: LoopExchangeFrame,
    pub redistributed: LoopExchangeFrame,
}

pub fn compare_named_exchange() -> Result<NamedExchangeComparison, NamedExchangeError> {
    let liquid = ClosedLoop::new([0.0, 80.0]).map_err(NamedExchangeError::Initial)?;
    let tracer = ExchangeStores::new(Nanomoles::new(82), Nanomoles::new(41));
    let law =
        PassiveTransferLaw::from_conductance(2.0 * LN_2 / 3.0).map_err(NamedExchangeError::Law)?;
    let step = HeldLoopExchange {
        duration: StepMs::from_millis(1000).ok_or(NamedExchangeError::Duration)?,
        drive_per_s: 0.0,
        return_per_s: 0.0,
        air_volume_l: 1.0,
        baseline_drive_volume_l: 1.0,
        liters_per_unit: 0.025,
    };
    let held_drive = LoopExchangeAssembly::new(liquid, tracer)
        .advance(step, law)
        .map_err(NamedExchangeError::Static)?;
    let redistributed = LoopExchangeAssembly::new(liquid, tracer)
        .advance(
            HeldLoopExchange {
                drive_per_s: LN_2,
                ..step
            },
            law,
        )
        .map_err(NamedExchangeError::Driven)?;
    Ok(NamedExchangeComparison {
        held_drive,
        redistributed,
    })
}

impl fmt::Display for NamedExchangeComparison {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "schema=1\nmodel=named-inert-exchange\nintended_use=fictional-simulation\nclinical_use=unsupported"
        )?;
        for boundary in BOUNDARIES {
            if boundary.kind == BoundaryKind::InertExchange {
                writeln!(
                    out,
                    "exchange_edge={}->{}",
                    boundary.from.as_str(),
                    boundary.to.as_str()
                )?;
            }
        }
        writeln!(
            out,
            "branch\telapsed_ms\tliquid_drive\tliquid_return\tdrive_volume_l\tair_tracer_nmol\tdrive_tracer_nmol\ttransfer_source\ttransfer_nmol"
        )?;
        for (branch, frame) in [
            ("held", self.held_drive),
            ("redistributed", self.redistributed),
        ] {
            let from = match frame.transfer.direction {
                ExchangeDirection::AirToFluid => CompartmentId::AirStore,
                ExchangeDirection::FluidToAir => CompartmentId::LiquidDriveStore,
            };
            let [drive, back] = frame.liquid_amounts;
            writeln!(
                out,
                "{branch}\t{}\t{drive}\t{back}\t{}\t{}\t{}\t{}\t{}",
                frame.elapsed_ms,
                frame.effective_drive_volume_l,
                frame.tracer_stores.air().get(),
                frame.tracer_stores.fluid().get(),
                from.as_str(),
                frame.transfer.amount.get()
            )?;
        }
        Ok(())
    }
}
