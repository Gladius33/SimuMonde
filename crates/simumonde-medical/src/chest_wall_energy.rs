//! Discrete per-phase work audit for the fictional air wall, not biological
//! energy, a continuous solver, or full coupled-system conservation.
use crate::{
    chest_wall_mechanics::{
        ChestWallError, ChestWallMechanics, ChestWallStep, HeldLiquidOccupancy,
    },
    respiratory_mechanics::HeldAirwayPressure,
    units::StepMs,
};

/// Pressure-volume units (cmH2O L). For contrast, algorithmic dissipation
/// is kept separate from the resistance term.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldWallEnergy {
    pub stored_start: f64,
    pub stored_end: f64,
    pub stored_change: f64,
    pub held_drive_work: f64,
    pub resistance_loss: f64,
    pub implicit_step_loss: f64,
    pub residual: f64,
    pub residual_bound: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuditedWallStep {
    pub step: ChestWallStep,
    pub energy: HeldWallEnergy,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WallEnergyError {
    Model(ChestWallError),
    UnresolvedRegionalBalance { region: usize },
    UnresolvedEnergyBalance,
    NumericRange,
}

fn audit(
    before: &ChestWallMechanics,
    after: ChestWallStep,
    duration: StepMs,
    airway: HeldAirwayPressure,
    muscle: HeldAirwayPressure,
    offset: f64,
) -> Result<HeldWallEnergy, WallEnergyError> {
    let [r0, r1, c0, c1, cw, v0, v1] = before.checkpoint_values();
    let resistance = [r0, r1];
    let compliance = [c0, c1];
    let initial = [v0, v1];
    let final_volumes = after.volumes_l;
    let delta: [f64; 2] = core::array::from_fn(|i| final_volumes[i] - initial[i]);
    let sum_delta = delta[0] + delta[1];
    let old_wall = (initial[0] + initial[1]) + offset;
    let new_wall = (final_volumes[0] + final_volumes[1]) + offset;
    let dt = duration.as_millis() as f64 / 1000.0;
    let relative_drive = airway.get() - muscle.get();
    for i in 0..2 {
        let terms = [
            relative_drive,
            final_volumes[i] / compliance[i],
            new_wall / cw,
            resistance[i] * delta[i] / dt,
        ];
        let scale = terms.iter().map(|x| x.abs()).sum::<f64>();
        let residual = terms[0] - terms[1] - terms[2] - terms[3];
        if !scale.is_finite() || !residual.is_finite() {
            return Err(WallEnergyError::NumericRange);
        }
        // Refuse rather than certify a rounded-away step. Check each region
        // separately so their forces cannot cancel out in a single ledger.
        if residual.abs() > 512.0 * f64::EPSILON * scale {
            return Err(WallEnergyError::UnresolvedRegionalBalance { region: i });
        }
    }
    let stored =
        |v: [f64; 2], wall: f64| 0.5 * (v[0] * v[0] / c0 + v[1] * v[1] / c1 + wall * wall / cw);
    let stored_start = stored(initial, old_wall);
    let stored_end = stored(final_volumes, new_wall);
    // Difference of quadratics without subtracting two large stored totals.
    let stored_change = 0.5
        * (delta[0] * (initial[0] + final_volumes[0]) / c0
            + delta[1] * (initial[1] + final_volumes[1]) / c1
            + sum_delta * (old_wall + new_wall) / cw);
    let held_drive_work = relative_drive * sum_delta;
    let resistance_loss = (r0 * delta[0] * delta[0] + r1 * delta[1] * delta[1]) / dt;
    let implicit_step_loss = stored(delta, sum_delta);
    let residual = held_drive_work - stored_change - resistance_loss - implicit_step_loss;
    let scale = held_drive_work.abs()
        + stored_change.abs()
        + resistance_loss
        + implicit_step_loss
        // Include opposite signed regional work even when its net is zero.
        + delta[0].abs() * ((initial[0].abs() + final_volumes[0].abs()) / c0)
        + delta[1].abs() * ((initial[1].abs() + final_volumes[1].abs()) / c1)
        + sum_delta.abs() * ((old_wall.abs() + new_wall.abs()) / cw);
    let residual_bound = 1024.0 * f64::EPSILON * scale;
    if [
        stored_start,
        stored_end,
        stored_change,
        held_drive_work,
        resistance_loss,
        implicit_step_loss,
        residual,
        residual_bound,
    ]
    .into_iter()
    .any(|value| !value.is_finite())
    {
        return Err(WallEnergyError::NumericRange);
    }
    if residual.abs() > residual_bound {
        return Err(WallEnergyError::UnresolvedEnergyBalance);
    }
    Ok(HeldWallEnergy {
        stored_start,
        stored_end,
        stored_change,
        held_drive_work,
        resistance_loss,
        implicit_step_loss,
        residual,
        residual_bound,
    })
}

/// Audit and advance a bounded wall phase using unchanged coefficients and a
/// constant, explicitly supplied occupancy. Nothing commits on failure.
///
/// The ledger excludes occupancy changes between calls, liquid work, and
/// energy discontinuities from reconfiguration. A successful audited call
/// certifies only this particular discrete equation and admits roundoff.
pub fn advance_wall_audit(
    wall: &mut ChestWallMechanics,
    duration: StepMs,
    airway: HeldAirwayPressure,
    muscle: HeldAirwayPressure,
    occupancy: HeldLiquidOccupancy,
) -> Result<AuditedWallStep, WallEnergyError> {
    let mut staged = *wall;
    let step = staged
        .advance_with_occupancy(duration, airway, muscle, occupancy)
        .map_err(WallEnergyError::Model)?;
    let energy = audit(
        wall,
        step,
        duration,
        airway,
        muscle,
        occupancy.displacement_l(),
    )?;
    *wall = staged;
    Ok(AuditedWallStep { step, energy })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressure(value: f64) -> HeldAirwayPressure {
        HeldAirwayPressure::from_cmh2o(value).unwrap()
    }
    fn ms(value: u64) -> StepMs {
        StepMs::from_millis(value).unwrap()
    }
    fn occupancy() -> HeldLiquidOccupancy {
        HeldLiquidOccupancy::new(0.0, 0.0).unwrap()
    }
    fn near(a: f64, b: f64) {
        assert!((a - b).abs() <= 2e-14, "{a} vs {b}");
    }

    #[test]
    fn exact_symmetric_phase_distinguishes_resistance_and_integrator_losses() {
        let mut wall = ChestWallMechanics::new([1.0; 2], [1.0; 2], 2.0, [0.0; 2]).unwrap();
        let phase = advance_wall_audit(
            &mut wall,
            ms(1000),
            pressure(3.0),
            pressure(0.0),
            occupancy(),
        )
        .unwrap();
        let ledger = phase.energy;
        // Both stores reach 1 L: each resistor dissipates 1 cmH2O L;
        // the model stores 2 and the implicit scheme dissipates another 2.
        assert_eq!(phase.step.volumes_l, [1.0; 2]);
        near(ledger.stored_start, 0.0);
        near(ledger.stored_end, 2.0);
        near(ledger.stored_change, 2.0);
        near(ledger.resistance_loss, 2.0);
        near(ledger.implicit_step_loss, 2.0);
        near(ledger.held_drive_work, 6.0);
        near(ledger.residual, 0.0);
    }

    #[test]
    fn held_offset_is_not_hidden_work_and_audit_does_not_change_wall_trajectory() {
        let mut audited =
            ChestWallMechanics::new([1.0, 3.0], [2.0, 4.0], 5.0, [0.25, -0.5]).unwrap();
        let mut plain = audited;
        let offset = HeldLiquidOccupancy::new(10.0, 1010.0).unwrap();
        for (dt, pa, pm) in [(25, 0.0, 1.0), (500, -0.5, 0.1), (250, 1.2, -0.7)] {
            let got = advance_wall_audit(&mut audited, ms(dt), pressure(pa), pressure(pm), offset)
                .unwrap();
            let expected = plain
                .advance_with_occupancy(ms(dt), pressure(pa), pressure(pm), offset)
                .unwrap();
            assert_eq!(got.step, expected);
            assert_eq!(audited, plain);
            near(
                got.energy.stored_change,
                got.energy.stored_end - got.energy.stored_start,
            );
            assert!(got.energy.resistance_loss >= 0.0 && got.energy.implicit_step_loss >= 0.0);
        }
    }

    #[test]
    fn rejects_a_rounded_away_force_without_committing_the_clock() {
        let mut wall = ChestWallMechanics::new([1e12; 2], [1e12; 2], 1e12, [1.0; 2]).unwrap();
        let earlier = wall;
        assert!(matches!(
            advance_wall_audit(
                &mut wall,
                ms(1),
                pressure(1e-10),
                pressure(0.0),
                occupancy()
            ),
            Err(WallEnergyError::UnresolvedRegionalBalance { .. })
        ));
        assert_eq!(wall, earlier);
        let before = wall;
        let ordinary = wall.advance(ms(1), pressure(1e-10), pressure(0.0)).unwrap();
        assert_eq!(ordinary.volumes_l, before.volume_excursions_l());
    }
}
