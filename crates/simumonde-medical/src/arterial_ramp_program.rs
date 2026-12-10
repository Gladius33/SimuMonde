//! Bounded standalone runner for a fictional passive store. These inputs
//! are circuit parameters and prescribed boundary flow, never patient data.
use crate::{
    arterial_reservoir::{
        ArterialReservoir, ComplianceMlPerMmhg, FlowMlPerS, PressureMmhg, ResistanceMmhgSPerMl,
        VolumeMl,
    },
    units::StepMs,
};
use std::fmt::Write;

pub const MAX_INPUT: usize = 4096;
const MAX_PHASE_MS: u64 = 10_000;
const MAX_PHASES: usize = 32;

fn scalar(input: &str, minimum: f64) -> Result<f64, &'static str> {
    let bad = "invalid bounded synthetic scalar";
    if input.is_empty()
        || input.len() > 24
        || !input.bytes().next().is_some_and(|b| b.is_ascii_digit())
        || !input.bytes().all(|b| b == b'.' || b.is_ascii_digit())
    {
        return Err(bad);
    }
    input
        .parse::<f64>()
        .ok()
        .filter(|v| (minimum..=10_000.0).contains(v))
        .ok_or(bad)
}

/// One header, initial circuit and inlet, then ordered positive durations
/// with explicit endpoint flows. Each phase starts at the preceding end.
/// Output is assembled only after every phase succeeds.
struct Program {
    model: ArterialReservoir,
    inlet: FlowMlPerS,
    phases: Vec<(StepMs, FlowMlPerS)>,
}

fn parse(bytes: &[u8]) -> Result<Program, &'static str> {
    let grammar = "invalid fictional ramp program grammar";
    if bytes.is_empty() || bytes.len() > MAX_INPUT || !bytes.is_ascii() {
        return Err(grammar);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| grammar)?;
    let mut lines = text.strip_suffix('\n').ok_or(grammar)?.split('\n');
    if lines.next() != Some("simumonde-synthetic-reservoir-ramp-v1") {
        return Err(grammar);
    }
    let mut setup = lines.next().ok_or(grammar)?.split('\t');
    if setup.next() != Some("circuit") {
        return Err(grammar);
    }
    let mut value = |min| scalar(setup.next().ok_or(grammar)?, min);
    let reference = PressureMmhg::new(value(0.0)?).map_err(|_| grammar)?;
    let compliance = ComplianceMlPerMmhg::new(value(0.000001)?).map_err(|_| grammar)?;
    let resistance = ResistanceMmhgSPerMl::new(value(0.000001)?).map_err(|_| grammar)?;
    let initial = VolumeMl::new(value(0.0)?).map_err(|_| grammar)?;
    let initial_inlet = FlowMlPerS::new(value(0.0)?).map_err(|_| grammar)?;
    if setup.next().is_some() {
        return Err(grammar);
    }
    let mut phases = Vec::new();
    for line in lines {
        let mut columns = line.split('\t');
        if phases.len() >= MAX_PHASES || columns.next() != Some("phase") {
            return Err(grammar);
        }
        let duration = columns.next().ok_or(grammar)?;
        if duration.starts_with('0') || !duration.bytes().all(|b| b.is_ascii_digit()) {
            return Err(grammar);
        }
        let duration = duration
            .parse::<u64>()
            .ok()
            .filter(|x| *x <= MAX_PHASE_MS)
            .and_then(StepMs::from_millis)
            .ok_or(grammar)?;
        let inlet =
            FlowMlPerS::new(scalar(columns.next().ok_or(grammar)?, 0.0)?).map_err(|_| grammar)?;
        if columns.next().is_some() {
            return Err(grammar);
        }
        phases.push((duration, inlet));
    }
    if phases.is_empty() {
        return Err(grammar);
    }
    let model = ArterialReservoir::new(reference, compliance, resistance, initial)
        .map_err(|_| "synthetic ramp model could not initialize")?;
    Ok(Program { model, inlet: initial_inlet, phases })
}

pub fn run(bytes: &[u8]) -> Result<String, &'static str> {
    let Program { mut model, mut inlet, phases } = parse(bytes)?;
    let computation = "synthetic ramp model could not advance";
    let mut report = String::from(
        "simumonde-synthetic-reservoir-ramp-trace-v1\nelapsed_ms\tinlet_start_ml_s\tinlet_end_ml_s\tentered_ml\texited_ml\tstored_ml\toutlet_end_ml_s\n",
    );
    for (duration, target) in phases {
        let step = model
            .advance_linear_inlet(duration, inlet, target)
            .map_err(|_| computation)?;
        writeln!(
            report,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            step.end.elapsed.as_millis(),
            inlet.get(),
            target.get(),
            step.entered.get(),
            step.exited.get(),
            step.end.excess_volume.get(),
            step.end.outflow.get()
        )
        .map_err(|_| computation)?;
        inlet = target;
    }
    Ok(report)
}
