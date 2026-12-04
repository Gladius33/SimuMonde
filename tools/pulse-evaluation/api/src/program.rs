//! Bounded synthetic control changes for a single provider-owned execution.
//! These are normalized software inputs, not doses or treatment instructions.
use crate::{
    Action, ProviderCapabilities, SimulationError, SimulationRequest, SyntheticProfile,
    series::SampleGrid, validate,
};

pub const MAX_CONTROL_CHANGES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlChange {
    pub offset_ms: u32,
    pub normalized_level: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgramError {
    EmptyOrTooMany,
    BadSchedule,
    UnsupportedChannel,
}

#[derive(Clone, Copy, Debug)]
pub struct ControlProgram<'a> {
    profile: SyntheticProfile,
    channel: &'a str,
    changes: &'a [ControlChange],
    samples: SampleGrid<'a>,
}

impl<'a> ControlProgram<'a> {
    /// A change at time t applies to the next integration step. The observation
    /// at t, if requested, is the state reached before applying the change.
    /// The first change is explicit. No operation may occur at the final clock.
    pub fn new(
        profile: SyntheticProfile,
        channel: &'a str,
        changes: &'a [ControlChange],
        samples: SampleGrid<'a>,
    ) -> Result<Self, ProgramError> {
        if changes.is_empty() || changes.len() > MAX_CONTROL_CHANGES {
            return Err(ProgramError::EmptyOrTooMany);
        }
        if changes[0].offset_ms != 0
            || changes.last().unwrap().offset_ms >= samples.horizon_ms()
            || !changes.windows(2).all(|p| p[0].offset_ms < p[1].offset_ms)
        {
            return Err(ProgramError::BadSchedule);
        }
        Ok(Self {
            profile,
            channel,
            changes,
            samples,
        })
    }

    pub fn validate(&self, caps: &ProviderCapabilities) -> Result<(), SimulationError> {
        if !caps.scheduled_channels.contains(&self.channel) {
            return Err(SimulationError::InvalidProgram(
                ProgramError::UnsupportedChannel,
            ));
        }
        for change in self.changes {
            validate(
                SimulationRequest {
                    profile: self.profile,
                    action: Action {
                        id: self.channel,
                        normalized_level: change.normalized_level,
                    },
                    duration_ms: self.samples.horizon_ms(),
                },
                caps,
            )?;
        }
        Ok(())
    }

    pub fn profile(&self) -> SyntheticProfile {
        self.profile
    }
    pub fn channel(&self) -> &str {
        self.channel
    }
    pub fn changes(&self) -> &[ControlChange] {
        self.changes
    }
    pub fn samples(&self) -> SampleGrid<'_> {
        self.samples
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BioGears820, Pulse440, SexModel};

    #[test]
    fn program_preserves_boundary_order_and_validates_every_level() {
        let p = SyntheticProfile {
            sex_model: SexModel::Female,
            age_years: 31.0,
            height_m: 1.65,
            weight_kg: 61.0,
        };
        let grid = SampleGrid::new(&[200, 400, 1500]).unwrap();
        let initial = ControlChange {
            offset_ms: 0,
            normalized_level: 0.0,
        };
        let middle = ControlChange {
            offset_ms: 400,
            normalized_level: 0.2,
        };
        let final_change = ControlChange {
            offset_ms: 1000,
            normalized_level: 0.0,
        };
        let valid = [initial, middle, final_change];
        let plan = ControlProgram::new(p, "exercise", &valid, grid).unwrap();
        assert_eq!(plan.changes(), &valid);
        assert!(plan.validate(Pulse440::declared_capabilities()).is_ok());
        assert!(matches!(
            plan.validate(BioGears820::declared_capabilities()),
            Err(SimulationError::InvalidProgram(
                ProgramError::UnsupportedChannel
            ))
        ));
        let missing_initial = [middle];
        let out_of_order = [initial, final_change, middle];
        let duplicate = [initial, middle, middle];
        let ending = [
            initial,
            ControlChange {
                offset_ms: 1500,
                ..final_change
            },
        ];
        for bad in [
            &missing_initial[..],
            &out_of_order[..],
            &duplicate[..],
            &ending[..],
        ] {
            assert!(matches!(
                ControlProgram::new(p, "exercise", bad, grid),
                Err(ProgramError::BadSchedule)
            ));
        }
        let invalid_late = [
            initial,
            middle,
            ControlChange {
                normalized_level: f64::NAN,
                ..final_change
            },
        ];
        let bad = ControlProgram::new(p, "exercise", &invalid_late, grid).unwrap();
        assert!(matches!(
            bad.validate(Pulse440::declared_capabilities()),
            Err(SimulationError::BadActionLevel)
        ));
        let unknown = [initial];
        let wrong_channel = ControlProgram::new(p, "none", &unknown, grid).unwrap();
        assert!(matches!(
            wrong_channel.validate(Pulse440::declared_capabilities()),
            Err(SimulationError::InvalidProgram(
                ProgramError::UnsupportedChannel
            ))
        ));
    }
}
