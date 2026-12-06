//! Bounded authored phases for the isolated mechanical wall work ledger.
use crate::{
    authored_program::{
        MAX_AUTHORED_PROGRAM_BYTES, MAX_AUTHORED_PROGRAM_MS, MAX_AUTHORED_PROGRAM_ROWS,
        MAX_AUTHORED_STEP_MS,
    },
    chest_wall_energy::{AuditedWallStep, WallEnergyError, advance_wall_audit},
    chest_wall_mechanics::{ChestWallMechanics, HeldLiquidOccupancy},
    respiratory_mechanics::HeldAirwayPressure,
    units::StepMs,
};
use core::fmt;

pub const WALL_ENERGY_PROGRAM_SCHEMA: &str = "p01-wall-energy-program-v1";
const COLUMNS: &str = "duration_ms\tairway_cmh2o\tmuscle_cmh2o";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WallProgramError {
    Header,
    Coefficients,
    Source,
    Phase { line: usize },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallProgramPhaseError {
    pub line: usize,
    pub source: WallEnergyError,
}

#[derive(Clone, Debug)]
pub struct WallEnergyProgram {
    initial: ChestWallMechanics,
    occupancy: HeldLiquidOccupancy,
    phases: Vec<(StepMs, HeldAirwayPressure, HeldAirwayPressure)>,
}

impl WallEnergyProgram {
    /// Parse one versioned ASCII document with constant wall parameters and
    /// constant occupancy for the entire authored trajectory.
    pub fn parse(bytes: &[u8]) -> Result<Self, WallProgramError> {
        use WallProgramError as E;
        if !bytes.is_ascii() || bytes.len() > MAX_AUTHORED_PROGRAM_BYTES {
            return Err(E::Source);
        }
        let mut lines = core::str::from_utf8(bytes).map_err(|_| E::Source)?.lines();
        if lines.next() != Some(WALL_ENERGY_PROGRAM_SCHEMA) {
            return Err(E::Header);
        }
        let mut setup = lines.next().ok_or(E::Header)?.split('\t');
        if setup.next() != Some("wall") {
            return Err(E::Header);
        }
        let (mut value, mut count) = ([0.0; 9], 0);
        for col in setup {
            *value.get_mut(count).ok_or(E::Coefficients)? =
                col.parse().map_err(|_| E::Coefficients)?;
            count += 1;
        }
        if count != value.len() {
            return Err(E::Coefficients);
        }
        let [r0, r1, c0, c1, cw, v0, v1, actual, reference] = value;
        let initial = ChestWallMechanics::new([r0, r1], [c0, c1], cw, [v0, v1])
            .map_err(|_| E::Coefficients)?;
        let occupancy = HeldLiquidOccupancy::new(actual, reference).map_err(|_| E::Coefficients)?;
        if lines.next() != Some(COLUMNS) {
            return Err(E::Header);
        }
        let mut elapsed = 0u64;
        let mut phases = Vec::new();
        for (index, row) in lines.enumerate() {
            let error = E::Phase { line: index + 4 };
            if index >= MAX_AUTHORED_PROGRAM_ROWS {
                return Err(error);
            }
            let mut fields = row.split('\t');
            let (Some(ms), Some(airway), Some(muscle), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            else {
                return Err(error);
            };
            if ms.is_empty() || !ms.as_bytes().iter().all(u8::is_ascii_digit) {
                return Err(error);
            }
            let ms: u64 = ms.parse().map_err(|_| error)?;
            let duration = StepMs::from_millis(ms)
                .filter(|_| ms <= MAX_AUTHORED_STEP_MS)
                .ok_or(error)?;
            elapsed = elapsed
                .checked_add(ms)
                .filter(|x| *x <= MAX_AUTHORED_PROGRAM_MS)
                .ok_or(error)?;
            let pressure = |x: &str| {
                let value = x.parse().map_err(|_| error)?;
                HeldAirwayPressure::from_cmh2o(value).map_err(|_| error)
            };
            phases.push((duration, pressure(airway)?, pressure(muscle)?));
        }
        if phases.is_empty() {
            return Err(E::Source);
        }
        Ok(Self {
            initial,
            occupancy,
            phases,
        })
    }

    /// The full report is returned only after every phase was audited.
    pub fn run(&self) -> Result<WallEnergyReport, WallProgramPhaseError> {
        let mut wall = self.initial;
        let mut steps = Vec::with_capacity(self.phases.len());
        for (i, &(dt, airway, muscle)) in self.phases.iter().enumerate() {
            let step = advance_wall_audit(&mut wall, dt, airway, muscle, self.occupancy).map_err(
                |source| WallProgramPhaseError {
                    line: i + 4,
                    source,
                },
            )?;
            steps.push(step);
        }
        Ok(WallEnergyReport(steps))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WallEnergyReport(Vec<AuditedWallStep>);

impl WallEnergyReport {
    pub fn steps(&self) -> &[AuditedWallStep] {
        &self.0
    }

    /// Versioned output that never implies continuous or coupled-system work.
    pub fn render(&self, out: &mut impl fmt::Write) -> fmt::Result {
        out.write_str(
            "simumonde-wall-energy-ledger-v1\theld-air-wall-only\tcmH2O*L\tnot-clinical\n",
        )?;
        out.write_str("elapsed_ms\tair0_L\tair1_L\tstored_start\tstored_end\tstored_change\theld_drive_work\tresistance_loss\timplicit_step_loss\tresidual\tresidual_bound\n")?;
        for entry in self.steps() {
            let e = entry.energy;
            write!(out, "{}", entry.step.elapsed_ms)?;
            for value in [
                entry.step.volumes_l[0],
                entry.step.volumes_l[1],
                e.stored_start,
                e.stored_end,
                e.stored_change,
                e.held_drive_work,
                e.resistance_loss,
                e.implicit_step_loss,
                e.residual,
                e.residual_bound,
            ] {
                write!(out, "\t{value:.17e}")?;
            }
            out.write_char('\n')?;
        }
        writeln!(out, "complete\t{}", self.steps().len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const HEADER: &str = "p01-wall-energy-program-v1\nwall\t1\t1\t1\t1\t2\t0\t0\t0\t0\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\n";

    #[test]
    fn bounded_authored_energy_reports_real_storage_continuity() {
        let script = format!("{HEADER}1000\t3\t0\n1000\t0\t0\n");
        let p = WallEnergyProgram::parse(script.as_bytes()).unwrap();
        let r = p.run().unwrap();
        let steps = r.steps();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].energy.stored_end, steps[1].energy.stored_start);
        assert_eq!(steps[0].energy.held_drive_work, 6.0);
        assert_eq!(steps[1].energy.held_drive_work, 0.0);
        assert!(steps[1].energy.stored_change < 0.0);
        let mut rendered = String::new();
        r.render(&mut rendered).unwrap();
        assert!(rendered.ends_with("complete\t2\n"));
    }

    #[test]
    fn bad_phase_or_bad_setup_never_yields_a_partial_ledger() {
        let script = format!("{HEADER}1000\t3\t0\n1000\t1000000000001\t0\n");
        assert_eq!(
            WallEnergyProgram::parse(script.as_bytes())
                .unwrap()
                .run()
                .unwrap_err()
                .line,
            5
        );
        let too_large = format!("{HEADER}0\t3\t0\n");
        assert_eq!(
            WallEnergyProgram::parse(too_large.as_bytes()).unwrap_err(),
            WallProgramError::Phase { line: 4 }
        );
        assert!(
            WallEnergyProgram::parse(
                format!("{}100\t0\t0\n", HEADER.replace("wall\t1", "wall\t0")).as_bytes()
            )
            .is_err()
        );
        assert!(
            WallEnergyProgram::parse(
                format!(
                    "{HEADER}{}",
                    "1\t1\t0\n".repeat(MAX_AUTHORED_PROGRAM_ROWS + 1)
                )
                .as_bytes()
            )
            .is_err()
        );
    }
}
