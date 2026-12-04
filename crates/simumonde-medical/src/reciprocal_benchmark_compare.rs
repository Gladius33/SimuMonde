//! Exact-clock comparison for a synthetic benchmark; no interpolation.
use crate::{
    authored_reciprocal_runner::AuthoredReciprocalFrame,
    reciprocal_benchmark_reference::ReciprocalBenchmarkReference,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ReciprocalBenchmarkComparison {
    pub rows_compared: usize,
    pub max_air_error_l: f64,
    pub max_liquid_a_error_ml: f64,
    pub max_held_a_error_pa: f64,
    pub first_mismatch_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReciprocalBenchmarkError {
    RowCount,
    Frontier { index: usize },
    NumericRange { index: usize },
}

/// Start at zero, requiring contiguous exact phase frontiers and the same
/// complete ordered endpoint grid as the reference. Tolerances are inclusive.
pub fn compare_reciprocal_benchmark(
    frames: &[AuthoredReciprocalFrame],
    reference: &ReciprocalBenchmarkReference,
) -> Result<ReciprocalBenchmarkComparison, ReciprocalBenchmarkError> {
    use ReciprocalBenchmarkError as Error;
    let rows = reference.rows();
    if frames.is_empty() || frames.len() != rows.len() {
        return Err(Error::RowCount);
    }
    let tolerance = reference.tolerances();
    let mut comparison = ReciprocalBenchmarkComparison {
        rows_compared: frames.len(),
        ..Default::default()
    };
    let mut frontier = 0_u64;
    for (index, (frame, row)) in frames.iter().zip(rows).enumerate() {
        let observed = &frame.observation;
        let end = frame.end_ms;
        if frame.start_ms != frontier
            || frontier.checked_add(frame.phase.duration.as_millis()) != Some(end)
            || [
                row.end_ms,
                observed.air.elapsed_ms,
                observed.liquid.state.elapsed_ms,
            ] != [end; 3]
        {
            return Err(Error::Frontier { index });
        }
        frontier = end;
        let [air_a, air_b] = observed.air.volumes_l;
        let [reference_a, reference_b] = row.air_l;
        let deltas = [
            (air_a - reference_a).abs(),
            (air_b - reference_b).abs(),
            (observed.liquid.state.a_ml - row.liquid_a_ml).abs(),
            (observed.applied_external_a.pascals() - row.held_a_pa).abs(),
        ];
        if !deltas.into_iter().all(f64::is_finite) {
            return Err(Error::NumericRange { index });
        }
        let [air_a, air_b, liquid, held] = deltas;
        let air = air_a.max(air_b);
        comparison.max_air_error_l = comparison.max_air_error_l.max(air);
        comparison.max_liquid_a_error_ml = comparison.max_liquid_a_error_ml.max(liquid);
        comparison.max_held_a_error_pa = comparison.max_held_a_error_pa.max(held);
        if air > tolerance.air_l || liquid > tolerance.liquid_a_ml || held > tolerance.held_a_pa {
            comparison.first_mismatch_ms.get_or_insert(end);
        }
    }
    Ok(comparison)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        authored_reciprocal_program::AuthoredReciprocalProgram,
        authored_reciprocal_runner::run_authored_reciprocal,
        chest_wall_mechanics::ChestWallMechanics,
        chest_wall_reciprocal_pair::ChestWallReciprocalPair,
        closed_compliant_pair::ClosedCompliantPair,
    };
    fn fixture() -> (Vec<AuthoredReciprocalFrame>, ReciprocalBenchmarkReference) {
        let air = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let liquid = ClosedCompliantPair::new(100.0, 100.0, 1.0, 1.0, 0.5).unwrap();
        let mut model = ChestWallReciprocalPair::new(air, liquid, 100.0).unwrap();
        let p = AuthoredReciprocalProgram::parse(
            concat!(
                "p01-reciprocal-program-v1\n",
                "duration_ms\tairway_cmh2o\tmuscle_cmh2o\texternal_b_pa\treturn_ml_per_s\n",
                "1000\t0\t0\t0\t0\n1000\t0\t0\t0\t0\n",
            )
            .as_bytes(),
        )
        .unwrap();
        let rows = run_authored_reciprocal(&mut model, &p).unwrap();
        let reference = ReciprocalBenchmarkReference::parse(
            concat!(
                "p01-reciprocal-benchmark-v1\ntolerances\t0.125\t1\t1\n",
                "end_ms\tair_region_0_l\tair_region_1_l\tliquid_a_ml\theld_a_pa\n",
                "1000\t0\t0\t100\t0\n2000\t0\t0\t100\t0\n",
            )
            .as_bytes(),
        )
        .unwrap();
        (rows, reference)
    }
    #[test]
    fn inclusiveness_earliest_failure_and_maximums_use_different_axes() {
        let (mut rows, reference) = fixture();
        rows[0].observation.air.volumes_l[0] = 0.125;
        assert_eq!(
            compare_reciprocal_benchmark(&rows, &reference)
                .unwrap()
                .first_mismatch_ms,
            None
        );
        rows[1].observation.air.volumes_l[1] = 0.25;
        rows[1].observation.liquid.state.a_ml = 103.0;
        let r = compare_reciprocal_benchmark(&rows, &reference).unwrap();
        assert_eq!(r.first_mismatch_ms, Some(2000));
        assert_eq!(r.max_air_error_l, 0.25);
        assert_eq!(r.max_liquid_a_error_ml, 3.0);
    }
    #[test]
    fn rejects_missing_or_incoherent_ends_and_nonfinite_observations() {
        let (mut rows, reference) = fixture();
        assert_eq!(
            compare_reciprocal_benchmark(&rows[..1], &reference),
            Err(ReciprocalBenchmarkError::RowCount)
        );
        rows[1].observation.air.elapsed_ms = 1999;
        assert_eq!(
            compare_reciprocal_benchmark(&rows, &reference),
            Err(ReciprocalBenchmarkError::Frontier { index: 1 })
        );
        rows[1].observation.air.elapsed_ms = 2000;
        rows[1].observation.air.volumes_l[0] = f64::NAN;
        assert_eq!(
            compare_reciprocal_benchmark(&rows, &reference),
            Err(ReciprocalBenchmarkError::NumericRange { index: 1 })
        );
    }
}
