//! Paired technical comparisons on one declared respiratory model.
use crate::{
    SimulationError, SyntheticProfile,
    respiratory_condition::RespiratoryShape,
    respiratory_controls::{RespiratoryControlPlan, RespiratoryStep},
};

/// Both runs share the authored initialization and one output grid. This
/// ensures that differences in requested time or profile are not mislabeled
/// as an effect of a different normalized exercise control.
pub struct RespiratoryComparison {
    reference: RespiratoryControlPlan,
    alternate: RespiratoryControlPlan,
    first_different_index: usize,
}

impl RespiratoryComparison {
    pub fn new(
        profile: SyntheticProfile,
        shape: RespiratoryShape,
        reference: Vec<RespiratoryStep>,
        alternate: Vec<RespiratoryStep>,
    ) -> Result<Self, SimulationError> {
        if reference.len() != alternate.len()
            || !reference
                .iter()
                .zip(&alternate)
                .all(|(r, a)| r.end_ms == a.end_ms)
        {
            return Err(SimulationError::InvalidComparison);
        }
        let first = reference
            .iter()
            .zip(&alternate)
            .position(|(r, a)| r.normalized_exercise != a.normalized_exercise)
            .ok_or(SimulationError::InvalidComparison)?;
        let reference = RespiratoryControlPlan::new(profile, shape, reference)?;
        let alternate = RespiratoryControlPlan::new(profile, shape, alternate)?;
        Ok(Self {
            reference,
            alternate,
            first_different_index: first,
        })
    }

    /// The number of complete earlier steps whose inputs are the same.
    pub fn common_control_steps(&self) -> usize {
        self.first_different_index
    }

    pub fn plans(&self) -> [&RespiratoryControlPlan; 2] {
        [&self.reference, &self.alternate]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile() -> SyntheticProfile {
        SyntheticProfile {
            sex_model: crate::SexModel::Female,
            age_years: 42.0,
            height_m: 1.67,
            weight_kg: 68.0,
        }
    }
    fn shape() -> RespiratoryShape {
        RespiratoryShape {
            bronchitis: 0.2,
            left_emphysema: 0.1,
            right_emphysema: 0.3,
        }
    }
    fn s(end_ms: u32, normalized_exercise: f64) -> RespiratoryStep {
        RespiratoryStep {
            end_ms,
            normalized_exercise,
        }
    }

    #[test]
    fn only_different_controls_on_the_same_checked_grid_are_comparable() {
        let reference = vec![s(1000, 0.0), s(2000, 0.0), s(10000, 0.0)];
        let alternate = vec![s(1000, -0.0), s(2000, 0.15), s(10000, 0.3)];
        assert_eq!(
            RespiratoryComparison::new(profile(), shape(), reference.clone(), alternate)
                .unwrap()
                .common_control_steps(),
            1
        );
        for bad in [
            reference.clone(),
            vec![s(1000, 0.0), s(2100, 0.1), s(10000, 0.3)],
            vec![s(1000, 0.0), s(2000, f64::NAN), s(10000, 0.3)],
            vec![s(1000, 0.0), s(2000, 0.31), s(10000, 0.3)],
            vec![s(1000, 0.0), s(2000, 0.15)],
        ] {
            assert!(
                RespiratoryComparison::new(profile(), shape(), reference.clone(), bad).is_err()
            );
        }
    }
}
