//! Fixed comparison of a passive mathematical compartment with and without
//! toy feedback. The coefficients are chosen for a closed-form audit,
//! not to represent a patient, treatment, device or medical control law.

use core::{f64::consts::LN_2, fmt};

use crate::{
    respiratory_mechanics::{HeldAirwayPressure, MechanicsError, PassiveCompartment, PassiveRc},
    synthetic_feedback::{Feedback, FeedbackError},
    synthetic_feedback_score::{FeedbackComparison, Sample, ScoreError, compare},
    units::StepMs,
};

pub const FEEDBACK_FIXTURE_SCHEMA: u32 = 1;
const DT_MS: u64 = 1000;
const ROWS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixtureRow {
    pub elapsed_ms: u64,
    pub disturbance_cmh2o: f64,
    pub open_cmh2o: f64,
    pub corrected_cmh2o: f64,
    pub open_excursion_l: f64,
    pub corrected_excursion_l: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Fixture {
    pub rows: Vec<FixtureRow>,
    pub comparison: FeedbackComparison,
}

#[derive(Debug)]
pub enum FixtureError {
    Duration,
    Mechanics(MechanicsError),
    Feedback(FeedbackError),
    Score(ScoreError),
}

impl From<MechanicsError> for FixtureError {
    fn from(value: MechanicsError) -> Self {
        Self::Mechanics(value)
    }
}

impl From<FeedbackError> for FixtureError {
    fn from(value: FeedbackError) -> Self {
        Self::Feedback(value)
    }
}

pub fn feedback_fixture() -> Result<Fixture, FixtureError> {
    let duration = StepMs::from_millis(DT_MS).ok_or(FixtureError::Duration)?;
    let parameters = PassiveRc::new(1.0 / LN_2, 1.0)?;
    let mut open = PassiveCompartment::new(parameters, 0.0)?;
    let mut corrected = open;
    let feedback = Feedback::new(0.5, 0.25)?;
    let mut evidence = Vec::with_capacity(ROWS);
    let mut open_trace = Vec::with_capacity(ROWS);
    let mut corrected_trace = Vec::with_capacity(ROWS);
    for index in 0..ROWS {
        let elapsed_ms = (index as u64 + 1) * DT_MS;
        let disturbance_cmh2o = if index == 0 { 1.0 } else { 0.0 };
        let disturbance = HeldAirwayPressure::from_cmh2o(disturbance_cmh2o)?;
        let corrected_command = feedback.command(disturbance, corrected.volume_excursion_l())?;
        let open_result = open.step(duration, disturbance)?;
        let corrected_result = corrected.step(duration, corrected_command)?;
        let open_excursion_l = open_result.volume_excursion_l;
        let corrected_excursion_l = corrected_result.volume_excursion_l;
        evidence.push(FixtureRow {
            elapsed_ms,
            disturbance_cmh2o,
            open_cmh2o: disturbance.get(),
            corrected_cmh2o: corrected_command.get(),
            open_excursion_l,
            corrected_excursion_l,
        });
        open_trace.push(Sample {
            elapsed_ms,
            excursion_l: open_excursion_l,
        });
        corrected_trace.push(Sample {
            elapsed_ms,
            excursion_l: corrected_excursion_l,
        });
    }
    let comparison = compare(&open_trace, &corrected_trace, DT_MS).map_err(FixtureError::Score)?;
    Ok(Fixture {
        rows: evidence,
        comparison,
    })
}

impl fmt::Display for Fixture {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(out, "schema={FEEDBACK_FIXTURE_SCHEMA}")?;
        writeln!(out, "fixture=synthetic-feedback")?;
        writeln!(out, "intended_use=fictional-simulation")?;
        writeln!(out, "release_ms={}", self.comparison.release_ms)?;
        writeln!(
            out,
            "open_peak_l={}",
            self.comparison.open.peak_abs_excursion_l
        )?;
        writeln!(
            out,
            "corrected_peak_l={}",
            self.comparison.corrected.peak_abs_excursion_l
        )?;
        writeln!(
            out,
            "open_area_l_s={}",
            self.comparison.open.integrated_abs_excursion_l_s
        )?;
        writeln!(
            out,
            "corrected_area_l_s={}",
            self.comparison.corrected.integrated_abs_excursion_l_s
        )?;
        writeln!(
            out,
            concat!(
                "elapsed_ms\tdisturbance_cmh2o\topen_command_cmh2o\tcorrected_command_cmh2o\t",
                "open_excursion_l\tcorrected_excursion_l"
            )
        )?;
        for row in &self.rows {
            writeln!(
                out,
                "{}\t{}\t{}\t{}\t{}\t{}",
                row.elapsed_ms,
                row.disturbance_cmh2o,
                row.open_cmh2o,
                row.corrected_cmh2o,
                row.open_excursion_l,
                row.corrected_excursion_l,
            )?;
        }
        Ok(())
    }
}
