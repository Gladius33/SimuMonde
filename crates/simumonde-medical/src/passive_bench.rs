//! Native fixed-workload timing for the isolated and assembled passive fixtures.

use std::{fmt, hint::black_box, time::Instant};

use crate::{calculated_scenario::calculated_scenario, physical_demo::passive_respiration};

pub const MAX_REPETITIONS: u32 = 1_000_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BenchWorkload {
    Respiration,
    CalculatedScenario,
}

impl BenchWorkload {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Respiration => "passive-respiration",
            Self::CalculatedScenario => "calculated-scenario",
        }
    }

    #[must_use]
    pub const fn rows_per_fixture(self) -> u32 {
        match self {
            Self::Respiration => 2,
            Self::CalculatedScenario => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BenchError {
    InvalidRepetitions,
    FixtureFailed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BenchReport {
    pub workload: BenchWorkload,
    pub repetitions: u32,
    pub observations: u32,
    pub wall_ns: u128,
}

impl fmt::Display for BenchReport {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "schema=1\nworkload={}\nrepetitions={}\nobservations={}\nwall_ns={}\n",
            self.workload.label(),
            self.repetitions,
            self.observations,
            self.wall_ns
        )
    }
}

/// Each repetition invokes the actual fixture from a fresh starting state.
/// Timing includes fixture initialization, model execution and result
/// creation; it does not include CLI formatting and process startup.
pub fn run(workload: BenchWorkload, repetitions: u32) -> Result<BenchReport, BenchError> {
    if !(1..=MAX_REPETITIONS).contains(&repetitions) {
        return Err(BenchError::InvalidRepetitions);
    }
    let started = Instant::now();
    for _ in 0..repetitions {
        match black_box(workload) {
            BenchWorkload::Respiration => {
                let frame =
                    black_box(passive_respiration()).map_err(|_| BenchError::FixtureFailed)?;
                black_box(frame.observations);
            }
            BenchWorkload::CalculatedScenario => {
                let frame =
                    black_box(calculated_scenario()).map_err(|_| BenchError::FixtureFailed)?;
                black_box(frame.observations);
            }
        }
    }
    Ok(BenchReport {
        workload,
        repetitions,
        observations: repetitions * workload.rows_per_fixture(),
        wall_ns: started.elapsed().as_nanos(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_real_workloads_report_exact_observation_counts() {
        for (workload, expected) in [
            (BenchWorkload::Respiration, 8),
            (BenchWorkload::CalculatedScenario, 12),
        ] {
            let report = run(workload, 4).unwrap();
            assert_eq!(report.workload, workload);
            assert_eq!(report.repetitions, 4);
            assert_eq!(report.observations, expected);
            assert!(
                report
                    .to_string()
                    .contains(&format!("observations={expected}\n"))
            );
        }
    }

    #[test]
    fn rejects_empty_or_unbounded_work_before_running_it() {
        for repetitions in [0, MAX_REPETITIONS + 1, u32::MAX] {
            assert_eq!(
                run(BenchWorkload::CalculatedScenario, repetitions),
                Err(BenchError::InvalidRepetitions)
            );
        }
    }
}
