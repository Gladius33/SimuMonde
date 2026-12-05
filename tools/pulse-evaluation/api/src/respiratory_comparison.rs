//! Paired technical comparisons on one declared respiratory model.
use crate::{
    Pulse440, SimulationError, SyntheticProfile,
    respiratory_condition::{RespiratorySample, RespiratoryShape},
    respiratory_controls::{RespiratoryControlPlan, RespiratoryControlTrace, RespiratoryStep},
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

/// Parse two explicit held-control columns with one shared endpoint grid.
/// Starting model parameters are authored once, not independently per arm.
pub fn parse_respiratory_comparison(
    bytes: &[u8],
) -> Result<RespiratoryComparison, crate::scenario::ScenarioError> {
    use crate::respiratory_controls::MAX_RESPIRATORY_STEPS;
    use crate::scenario::ScenarioError::{BadSchema, BadValue, TooLarge};
    if bytes.len() > 2048 {
        return Err(TooLarge);
    }
    let text = std::str::from_utf8(bytes)
        .ok()
        .filter(|s| s.is_ascii())
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(BadSchema)?;
    let mut lines = text.split('\n');
    if lines.next() != Some("simumonde-synthetic-respiratory-comparison-v1") {
        return Err(BadSchema);
    }
    let profile = lines.next().ok_or(BadSchema)?;
    let mut condition = String::new();
    let mut reference = Vec::new();
    let mut alternate = Vec::new();
    for line in lines {
        if line.starts_with("pair-step\t") {
            if reference.len() >= MAX_RESPIRATORY_STEPS {
                return Err(BadValue);
            }
            let fields = line.split('\t').collect::<Vec<_>>();
            let ["pair-step", end, reference_level, alternate_level] = fields.as_slice() else {
                return Err(BadSchema);
            };
            if end.is_empty() || !end.bytes().all(|n| n.is_ascii_digit()) {
                return Err(BadValue);
            }
            let end_ms = end.parse().map_err(|_| BadValue)?;
            reference.push(RespiratoryStep {
                end_ms,
                normalized_exercise: reference_level.parse().map_err(|_| BadValue)?,
            });
            alternate.push(RespiratoryStep {
                end_ms,
                normalized_exercise: alternate_level.parse().map_err(|_| BadValue)?,
            });
        } else {
            if !reference.is_empty()
                || !(line.starts_with("condition\t") || line.starts_with("parameter\t"))
            {
                return Err(BadSchema);
            }
            condition.push_str(line);
            condition.push('\n');
        }
    }
    let end = reference.last().ok_or(BadSchema)?.end_ms;
    let baseline = format!(
        "simumonde-synthetic-respiratory-baseline-v1\n{profile}\nduration-ms\t{end}\n{condition}"
    );
    let baseline = crate::respiratory_condition::parse_respiratory_document(baseline.as_bytes())
        .map_err(|_| BadValue)?;
    let shape = baseline.condition.ok_or(BadSchema)?;
    RespiratoryComparison::new(baseline.profile, shape, reference, alternate).map_err(|_| BadValue)
}

#[derive(Debug)]
pub struct RespiratoryPairedRow {
    pub end_ms: u32,
    pub reference_control: f64,
    pub alternate_control: f64,
    pub reference: RespiratorySample,
    pub alternate: RespiratorySample,
}

#[derive(Debug)]
pub struct RespiratoryComparisonTrace {
    pub native_revision: String,
    pub common_baseline: RespiratorySample,
    pub common_control_steps: usize,
    pub first_observed_difference_ms: Option<u32>,
    pub rows: Vec<RespiratoryPairedRow>,
}

fn same_signals(left: RespiratorySample, right: RespiratorySample) -> bool {
    left.respiration_per_min.to_bits() == right.respiration_per_min.to_bits()
        && left.tidal_volume_ml.to_bits() == right.tidal_volume_ml.to_bits()
        && left.pulmonary_ventilation_l_per_min.to_bits()
            == right.pulmonary_ventilation_l_per_min.to_bits()
}

fn paired(
    reference: RespiratoryControlTrace,
    alternate: RespiratoryControlTrace,
    common: usize,
) -> Result<RespiratoryComparisonTrace, SimulationError> {
    if reference.native_revision != alternate.native_revision {
        return Err(SimulationError::UnexpectedProvider);
    }
    if reference.baseline.clock_seconds.to_bits() != alternate.baseline.clock_seconds.to_bits()
        || !same_signals(reference.baseline, alternate.baseline)
    {
        return Err(SimulationError::IncompatibleBaseline);
    }
    if reference.observations.len() != alternate.observations.len()
        || common >= reference.observations.len()
    {
        return Err(SimulationError::InvalidProviderOutput);
    }
    let mut first_observed_difference_ms = None;
    let mut rows = Vec::with_capacity(reference.observations.len());
    for (index, ((r, reference), (a, alternate))) in reference
        .observations
        .into_iter()
        .zip(alternate.observations)
        .enumerate()
    {
        if r.end_ms != a.end_ms
            || reference.clock_seconds.to_bits() != alternate.clock_seconds.to_bits()
        {
            return Err(SimulationError::InvalidProviderOutput);
        }
        if !same_signals(reference, alternate) {
            if index < common {
                return Err(SimulationError::IncompatibleBaseline);
            }
            first_observed_difference_ms.get_or_insert(r.end_ms);
        }
        rows.push(RespiratoryPairedRow {
            end_ms: r.end_ms,
            reference_control: r.normalized_exercise,
            alternate_control: a.normalized_exercise,
            reference,
            alternate,
        });
    }
    Ok(RespiratoryComparisonTrace {
        native_revision: reference.native_revision,
        common_baseline: reference.baseline,
        common_control_steps: common,
        first_observed_difference_ms,
        rows,
    })
}

impl Pulse440 {
    /// Fresh independent processes; no copied native snapshot, fallback,
    /// partial response or clinical interpretation of an observed difference.
    pub fn compare_respiratory_controls(
        &self,
        request: &RespiratoryComparison,
    ) -> Result<RespiratoryComparisonTrace, SimulationError> {
        let [reference, alternate] = request.plans();
        let a = self.run_respiratory_controls(reference)?;
        let b = self.run_respiratory_controls(alternate)?;
        paired(a, b, request.common_control_steps())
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

    fn sample(clock_seconds: f64, volume: f64) -> RespiratorySample {
        RespiratorySample {
            clock_seconds,
            respiration_per_min: 15.0,
            tidal_volume_ml: volume,
            pulmonary_ventilation_l_per_min: 6.5,
        }
    }
    fn trace(final_volume: f64) -> RespiratoryControlTrace {
        RespiratoryControlTrace {
            native_revision: "5e29e5b".into(),
            baseline: sample(0.0, 420.0),
            observations: vec![
                (s(1000, 0.0), sample(1.0, 420.0)),
                (s(2000, 0.2), sample(2.0, final_volume)),
            ],
        }
    }
    #[test]
    fn distinguishes_no_observed_effect_from_measured_post_boundary_difference() {
        assert_eq!(
            paired(trace(421.0), trace(421.0), 1)
                .unwrap()
                .first_observed_difference_ms,
            None
        );
        assert_eq!(
            paired(trace(421.0), trace(423.0), 1)
                .unwrap()
                .first_observed_difference_ms,
            Some(2000)
        );
        let mut bad = trace(421.0);
        bad.baseline.tidal_volume_ml = 420_f64.next_up();
        assert!(matches!(
            paired(trace(421.0), bad, 1),
            Err(SimulationError::IncompatibleBaseline)
        ));
        let mut bad = trace(421.0);
        bad.observations[0].1.tidal_volume_ml = 421.0;
        assert!(matches!(
            paired(trace(421.0), bad, 1),
            Err(SimulationError::IncompatibleBaseline)
        ));
        let mut bad = trace(421.0);
        bad.observations[1].1.clock_seconds = 2.1;
        assert!(matches!(
            paired(trace(421.0), bad, 1),
            Err(SimulationError::InvalidProviderOutput)
        ));
    }

    #[test]
    fn one_authored_document_cannot_hide_a_second_profile_or_an_equivalent_alternate() {
        let doc = "simumonde-synthetic-respiratory-comparison-v1\nprofile\tfemale\t42\t1.67\t68\ncondition\tchronic-obstructive-pulmonary-disease\nparameter\tbronchitis\t0.2\nparameter\tleft-emphysema\t0.1\nparameter\tright-emphysema\t0.3\npair-step\t1000\t0\t0\npair-step\t2000\t0\t0.2\n";
        assert_eq!(
            parse_respiratory_comparison(doc.as_bytes())
                .unwrap()
                .common_control_steps(),
            1
        );
        for bad in [
            doc.replace("2000\t0\t0.2", "2000\t0\t-0"),
            doc.replace("pair-step\t2000", "profile\tother\npair-step\t2000"),
            doc.replace("2000\t0\t0.2", "1000\t0\t0.2"),
        ] {
            assert!(parse_respiratory_comparison(bad.as_bytes()).is_err());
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
