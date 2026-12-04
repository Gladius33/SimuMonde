//! Strict one-process stepping plan and native receipts, for synthetic inputs.
use std::fmt::Write as _;

use crate::{
    Action, NativeAdapter, Observation, ProviderCapabilities, SimulationError, SimulationRequest,
    SyntheticProfile, validate,
};

pub const MAX_WARM_STEPS: usize = 16;
#[derive(Clone, Copy, Debug)]
pub struct WarmStep {
    pub end_ms: u32,
    pub normalized_level: f64,
}

pub(crate) fn valid_step(previous: u32, step: WarmStep) -> bool {
    step.end_ms <= 60_000
        && matches!(step.end_ms.checked_sub(previous), Some(100..=10_000))
        && step.normalized_level.is_finite()
        && (0.0..=0.3).contains(&step.normalized_level)
}

pub struct WarmPlan {
    profile: SyntheticProfile,
    steps: Vec<WarmStep>,
}

impl WarmPlan {
    pub fn new(profile: SyntheticProfile, steps: Vec<WarmStep>) -> Result<Self, SimulationError> {
        if steps.is_empty() || steps.len() > MAX_WARM_STEPS {
            return Err(SimulationError::InvalidWarmPlan);
        }
        let mut previous = 0u32;
        for step in &steps {
            if !valid_step(previous, *step) {
                return Err(SimulationError::InvalidWarmPlan);
            }
            previous = step.end_ms;
        }
        Ok(Self { profile, steps })
    }

    pub fn validate(&self, caps: &ProviderCapabilities) -> Result<(), SimulationError> {
        if !caps.warm_plan || !caps.scheduled_channels.contains(&"exercise") {
            return Err(SimulationError::UnsupportedWarmPlan);
        }
        let mut previous = 0;
        for step in &self.steps {
            validate(
                SimulationRequest {
                    profile: self.profile,
                    action: Action {
                        id: "exercise",
                        normalized_level: step.normalized_level,
                    },
                    duration_ms: step.end_ms - previous,
                },
                caps,
            )?;
            previous = step.end_ms;
        }
        Ok(())
    }

    pub fn profile(&self) -> SyntheticProfile {
        self.profile
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut body = String::new();
        for step in &self.steps {
            writeln!(body, "step\t{}\t{}", step.end_ms, step.normalized_level)
                .expect("writing to String is infallible");
        }
        body.push_str("quit\n");
        body.into_bytes()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WarmObservation {
    pub end_ms: u32,
    pub normalized_level: f64,
    pub observation: Observation,
    pub apply_and_advance_us: u64,
}

#[derive(Debug)]
pub struct WarmTrace {
    pub native_revision: String,
    pub starting_clock_seconds: f64,
    pub steps: Vec<WarmObservation>,
}

pub(crate) fn decode(raw: &[u8], plan: &WarmPlan) -> Result<WarmTrace, SimulationError> {
    use SimulationError::{InvalidProviderOutput as Invalid, UnexpectedProvider};
    let text = std::str::from_utf8(raw).map_err(|_| Invalid)?;
    let mut lines = text.strip_suffix('\n').ok_or(Invalid)?.lines();
    let header = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let ["simumonde-native-warm-session-v1", "4.4.0", revision, base] = header.as_slice() else {
        return Err(Invalid);
    };
    if !NativeAdapter::Pulse.accepts_revision(revision) {
        return Err(UnexpectedProvider);
    }
    let finite = |value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or(Invalid)
    };
    let origin = finite(base)?;
    if origin < 0.0 {
        return Err(Invalid);
    }
    let mut rows = Vec::with_capacity(plan.steps.len());
    let mut last_clock = origin;
    for step in &plan.steps {
        let row = decode_step(lines.next().ok_or(Invalid)?, *step, origin, last_clock)?;
        last_clock = row.observation.simulation_seconds;
        rows.push(row);
    }
    let complete = lines.next().ok_or(Invalid)?.split('\t').collect::<Vec<_>>();
    let ["complete", count, end] = complete.as_slice() else {
        return Err(Invalid);
    };
    if count.parse::<usize>() != Ok(rows.len())
        || end.parse::<u32>() != Ok(rows.last().ok_or(Invalid)?.end_ms)
        || lines.next().is_some()
    {
        return Err(Invalid);
    }
    Ok(WarmTrace {
        native_revision: (*revision).to_string(),
        starting_clock_seconds: origin,
        steps: rows,
    })
}

pub(crate) fn decode_step(
    row: &str,
    step: WarmStep,
    origin: f64,
    last_clock: f64,
) -> Result<WarmObservation, SimulationError> {
    use SimulationError::InvalidProviderOutput as Invalid;
    let finite = |value: &str| {
        value
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or(Invalid)
    };
    let data = row.split('\t').collect::<Vec<_>>();
    let ["step", end, level, clock, heart, breath, us] = data.as_slice() else {
        return Err(Invalid);
    };
    let observed = Observation {
        simulation_seconds: finite(clock)?,
        heart_rate_per_min: finite(heart)?,
        breaths_per_min: finite(breath)?,
    };
    let apply_and_advance_us = us
        .parse::<u64>()
        .ok()
        .filter(|n| (1..=120_000_000).contains(n))
        .ok_or(Invalid)?;
    if end.parse::<u32>() != Ok(step.end_ms)
        || finite(level)?.to_bits() != step.normalized_level.to_bits()
        || observed.heart_rate_per_min <= 0.0
        || observed.breaths_per_min <= 0.0
        || observed.simulation_seconds <= last_clock
        || ((observed.simulation_seconds - origin) - f64::from(step.end_ms) / 1000.0).abs() > 1e-8
    {
        return Err(Invalid);
    }
    Ok(WarmObservation {
        end_ms: step.end_ms,
        normalized_level: step.normalized_level,
        observation: observed,
        apply_and_advance_us,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BioGears820, Pulse440, scenario::WarmScenario};
    #[test]
    fn one_owned_clock_and_final_receipt_are_required() {
        let doc = WarmScenario::parse(b"simumonde-synthetic-warm-plan-v1\nprofile\tmale\t35\t1.78\t75\nstep\t1000\t0.15\nstep\t2000\t0\n").unwrap();
        let p = doc.plan();
        p.validate(Pulse440::declared_capabilities()).unwrap();
        assert!(p.validate(BioGears820::declared_capabilities()).is_err());
        assert_eq!(p.encode(), b"step\t1000\t0.15\nstep\t2000\t0\nquit\n");
        let good = "simumonde-native-warm-session-v1\t4.4.0\t5e29e5b\t5\nstep\t1000\t0.15\t6\t70\t14\t100\nstep\t2000\t0\t7\t69\t13\t100\ncomplete\t2\t2000\n";
        assert_eq!(decode(good.as_bytes(), p).unwrap().steps.len(), 2);
        for bad in [
            good.replace("\t0\t7\t", "\t0\t6\t"),
            good.replace("complete\t2\t2000", "complete\t1\t1000"),
            good.replace("complete\t2\t2000\n", ""),
            good.replace("\t0.15\t6\t", "\t0.1\t6\t"),
        ] {
            assert!(decode(bad.as_bytes(), p).is_err());
        }
    }
}
