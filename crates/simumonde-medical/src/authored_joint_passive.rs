//! Caller-authored schedules for the optional simultaneous reference. Only
//! a passive schedule qualifies; imposed return is rejected before advancing.
use crate::{
    authored_reciprocal_program::{AuthoredReciprocalProgram, AuthoredReciprocalProgramError},
    chest_wall_reciprocal_pair::ChestWallReciprocalPair,
    joint_passive_reference::JointPassiveError,
    joint_passive_work::{JointPassiveWork, advance_joint_passive_work},
};

pub const JOINT_EXECUTION_POLICY: &str = "joint-passive-work-be-v1";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AuthoredJointError {
    Source(AuthoredReciprocalProgramError),
    ImposedReturn {
        phase: usize,
    },
    InitialFrontier,
    Ordinal,
    Phase {
        phase: usize,
        source: JointPassiveError,
    },
}

#[derive(Clone, Debug)]
pub struct AuthoredJointPassive {
    source: Vec<u8>,
    program: AuthoredReciprocalProgram,
}

#[derive(Clone, Debug, PartialEq)]
pub struct JointRun {
    pub rows: Vec<JointPassiveWork>,
    pub final_state: ChestWallReciprocalPair,
}

impl AuthoredJointPassive {
    pub fn parse(source: &[u8]) -> Result<Self, AuthoredJointError> {
        let program =
            AuthoredReciprocalProgram::parse(source).map_err(AuthoredJointError::Source)?;
        if let Some(i) = program
            .steps()
            .iter()
            .position(|phase| phase.return_ml_per_s != 0.0)
        {
            return Err(AuthoredJointError::ImposedReturn { phase: i + 1 });
        }
        Ok(Self {
            source: source.to_vec(),
            program,
        })
    }

    pub fn source(&self) -> &[u8] {
        &self.source
    }

    pub(crate) fn typed_phases(
        &self,
    ) -> &[crate::authored_reciprocal_program::AuthoredReciprocalPhase] {
        self.program.steps()
    }

    pub fn phases(&self) -> usize {
        self.program.steps().len()
    }

    /// The caller provides a validated mechanical initial state, not data
    /// about a patient. A failed later phase publishes no partial trace.
    pub fn run(&self, initial: ChestWallReciprocalPair) -> Result<JointRun, AuthoredJointError> {
        self.prefix(initial, self.phases())
    }

    pub(crate) fn prefix(
        &self,
        initial: ChestWallReciprocalPair,
        count: usize,
    ) -> Result<JointRun, AuthoredJointError> {
        if initial.elapsed_ms() != 0 {
            return Err(AuthoredJointError::InitialFrontier);
        }
        self.span(initial, 0, count)
    }

    pub(crate) fn span(
        &self,
        mut state: ChestWallReciprocalPair,
        start: usize,
        end: usize,
    ) -> Result<JointRun, AuthoredJointError> {
        if !(start < end && end <= self.phases()) {
            return Err(AuthoredJointError::Ordinal);
        }
        let mut rows = Vec::with_capacity(end - start);
        for (i, phase) in self.program.steps()[start..end].iter().enumerate() {
            rows.push(
                advance_joint_passive_work(&mut state, phase.duration, phase.held).map_err(
                    |source| AuthoredJointError::Phase {
                        phase: start + i + 1,
                        source,
                    },
                )?,
            );
        }
        Ok(JointRun {
            rows,
            final_state: state,
        })
    }
}

/// Default zero-time mechanical setup for the command-line worked example.
/// Library callers can supply their own separately validated setup.
pub fn demonstration_initial() -> ChestWallReciprocalPair {
    ChestWallReciprocalPair::new(
        crate::chest_wall_mechanics::ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2])
            .unwrap(),
        crate::closed_compliant_pair::ClosedCompliantPair::new(120.0, 80.0, 2.0, 2.0, 0.5).unwrap(),
        120.0,
    )
    .unwrap()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) const SOURCE: &[u8] = b"p01-reciprocal-program-v1\nduration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n1000\t1\t0\t0\t0\n500\t0.75\t0.15\t-2\t0\n1250\t-0.2\t-0.1\t1\t0\n";

    #[test]
    fn caller_authored_joint_trial_rejects_late_return_before_solving() {
        let mut changed = SOURCE.to_vec();
        let last = changed.len() - 2;
        changed[last] = b'1';
        assert!(matches!(
            AuthoredJointPassive::parse(&changed),
            Err(AuthoredJointError::ImposedReturn { phase: 3 })
        ));
        let program = AuthoredJointPassive::parse(SOURCE).unwrap();
        let r = program.run(demonstration_initial()).unwrap();
        assert_eq!(r.rows.len(), 3);
        assert_eq!(r.final_state.elapsed_ms(), 2750);
    }
}
