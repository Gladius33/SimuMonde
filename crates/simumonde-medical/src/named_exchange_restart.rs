//! Restart the exact named fictional timeline from a verified checkpoint.
//!
//! The accepted snapshots are the two interior frontiers of the fixed
//! scenario. The model's byte encoding is compared to the recomputed expected
//! prefix, not to formatted output. Save never replaces an existing path and
//! replay is read only. This is format and fixture validation, not file
//! authentication, inter-version migration, or a clinical capability.

use std::{fmt, path::Path};

use crate::{
    checkpoint_file::{CheckpointFileError, read_bounded_regular, write_new_record},
    exchange_contract::ExchangeDirection,
    loop_exchange_assembly::{LoopExchangeAssembly, LoopExchangeFrame},
    loop_exchange_checkpoint::{LOOP_EXCHANGE_CHECKPOINT_LEN, LoopExchangeCheckpointError},
    named_exchange_timeline::{
        NamedTimelineError, named_exchange_timeline_fixture, run_named_exchange_segment,
    },
};

#[derive(Debug)]
pub enum NamedRestartError {
    Timeline(NamedTimelineError),
    File(CheckpointFileError),
    Checkpoint(LoopExchangeCheckpointError),
    InvalidSplit,
    PrefixMismatch,
}

impl From<NamedTimelineError> for NamedRestartError {
    fn from(error: NamedTimelineError) -> Self {
        Self::Timeline(error)
    }
}

impl From<CheckpointFileError> for NamedRestartError {
    fn from(error: CheckpointFileError) -> Self {
        Self::File(error)
    }
}

#[derive(Clone, Debug)]
pub struct NamedExchangeSegment(Vec<LoopExchangeFrame>);

pub fn run() -> Result<NamedExchangeSegment, NamedRestartError> {
    let mut scenario = named_exchange_timeline_fixture()?;
    Ok(NamedExchangeSegment(run_named_exchange_segment(
        &mut scenario.initial,
        &scenario.steps,
        scenario.law,
    )?))
}

pub fn save(path: &Path, completed: usize) -> Result<NamedExchangeSegment, NamedRestartError> {
    let mut scenario = named_exchange_timeline_fixture()?;
    if !(1..scenario.steps.len()).contains(&completed) {
        return Err(NamedRestartError::InvalidSplit);
    }
    let frames = run_named_exchange_segment(
        &mut scenario.initial,
        &scenario.steps[..completed],
        scenario.law,
    )?;
    write_new_record(path, &scenario.initial.encode_checkpoint())?;
    Ok(NamedExchangeSegment(frames))
}

pub fn resume(path: &Path) -> Result<NamedExchangeSegment, NamedRestartError> {
    let encoded = read_bounded_regular(path, LOOP_EXCHANGE_CHECKPOINT_LEN)?;
    let mut loaded =
        LoopExchangeAssembly::decode_checkpoint(&encoded).map_err(NamedRestartError::Checkpoint)?;
    let mut scenario = named_exchange_timeline_fixture()?;
    let split = (1..scenario.steps.len()).find_map(|index| {
        let duration = scenario.steps[..index]
            .iter()
            .map(|step| step.duration.as_millis())
            .sum::<u64>();
        (duration == loaded.elapsed_ms()).then_some(index)
    });
    let completed = split.ok_or(NamedRestartError::InvalidSplit)?;
    run_named_exchange_segment(
        &mut scenario.initial,
        &scenario.steps[..completed],
        scenario.law,
    )?;
    if scenario.initial.encode_checkpoint() != encoded.as_slice() {
        return Err(NamedRestartError::PrefixMismatch);
    }
    Ok(NamedExchangeSegment(run_named_exchange_segment(
        &mut loaded,
        &scenario.steps[completed..],
        scenario.law,
    )?))
}

impl fmt::Display for NamedExchangeSegment {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            out,
            "schema=1\nmodel=named-inert-exchange-timeline\nintended_use=fictional-simulation\nclinical_use=unsupported"
        )?;
        writeln!(
            out,
            "elapsed_ms\tliquid_drive\tliquid_return\tdrive_volume_l\tair_tracer_nmol\tdrive_tracer_nmol\ttransfer_source\ttransfer_nmol"
        )?;
        for frame in &self.0 {
            use crate::fictional_compartments::CompartmentId;
            let source = match frame.transfer.direction {
                ExchangeDirection::AirToFluid => CompartmentId::AirStore,
                ExchangeDirection::FluidToAir => CompartmentId::LiquidDriveStore,
            };
            let [drive, back] = frame.liquid_amounts;
            writeln!(
                out,
                "{}\t{drive}\t{back}\t{}\t{}\t{}\t{}\t{}",
                frame.elapsed_ms,
                frame.effective_drive_volume_l,
                frame.tracer_stores.air().get(),
                frame.tracer_stores.fluid().get(),
                source.as_str(),
                frame.transfer.amount.get()
            )?;
        }
        Ok(())
    }
}
