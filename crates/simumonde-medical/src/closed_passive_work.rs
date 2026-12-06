//! Closed-form pressure-volume work for two isolated fictional liquid stores.
//! This audit covers one passive link under held gauges and no imposed return.
use crate::{
    closed_compliant_pair::{
        ClosedCompliantPair, ClosedCompliantPairError, ClosedCompliantPairStep,
    },
    shared_gauge_pressure::GaugePressurePa,
    units::StepMs,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PassiveLiquidWork {
    pub step: ClosedCompliantPairStep,
    /// Two signed exterior work terms, A and B, in Pa*mL.
    pub exterior_work: [f64; 2],
    pub stored_change: f64,
    pub resistance_loss: f64,
    pub residual: f64,
    pub residue_bound: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PassiveLiquidWorkError {
    Model(ClosedCompliantPairError),
    UnresolvedTransfer,
    UnresolvedEnergy,
    NumericRange,
}

/// Audit the passive analytic trajectory without altering the solver's
/// arithmetic. Refuse rather than certify work that rounded out of storage.
pub fn advance_passive_liquid_work(
    model: &mut ClosedCompliantPair,
    dt: StepMs,
    a: GaugePressurePa,
    b: GaugePressurePa,
) -> Result<PassiveLiquidWork, PassiveLiquidWorkError> {
    use PassiveLiquidWorkError as E;
    let [total, start_a, ia, ib, conductance] = model.checkpoint_values();
    let mut staged = *model;
    let step = staged.advance(dt, a, b).map_err(E::Model)?;
    let start_b = total - start_a;
    let offset = a.pascals() - b.pascals();
    let initial_drop = start_a.mul_add(ia, (-start_b).mul_add(ib, offset));
    let rate = conductance * (ia + ib);
    let scaled_dt = rate * (dt.as_millis() as f64 / 1000.0);
    let alpha = -(-scaled_dt).exp_m1();
    let analytic_amount = (initial_drop / (ia + ib)) * alpha;
    let committed_amount = start_a - step.a_ml;
    let transfer = step.transferred_a_to_b_ml;
    let stored_change =
        0.5 * committed_amount * ((start_b + step.b_ml) * ib - (start_a + step.a_ml) * ia);
    let resistance_loss =
        0.5 * (initial_drop / (ia + ib)) * initial_drop * -(-2.0 * scaled_dt).exp_m1();
    let exterior_work = [
        a.pascals() * committed_amount,
        -b.pascals() * committed_amount,
    ];
    let net_work = offset * committed_amount;
    let residual = net_work - stored_change - resistance_loss;
    let bound = 1024.0
        * f64::EPSILON
        * (net_work.abs()
            + stored_change.abs()
            + resistance_loss
            + 0.5
                * committed_amount.abs()
                * ((start_b + step.b_ml) * ib + (start_a + step.a_ml) * ia));
    if [
        analytic_amount,
        transfer,
        committed_amount,
        stored_change,
        resistance_loss,
        exterior_work[0],
        exterior_work[1],
        residual,
        bound,
    ]
    .into_iter()
    .any(|value| !value.is_finite())
    {
        return Err(E::NumericRange);
    }
    let transfer_bound = 1024.0 * f64::EPSILON * (analytic_amount.abs() + transfer.abs());
    let committed_bound = 16.0 * f64::EPSILON * (total + transfer.abs());
    if (analytic_amount - transfer).abs() > transfer_bound
        || (transfer - committed_amount).abs() > committed_bound
        || (committed_amount == 0.0 && analytic_amount != 0.0)
    {
        return Err(E::UnresolvedTransfer);
    }
    if residual.abs() > bound {
        return Err(E::UnresolvedEnergy);
    }
    *model = staged;
    Ok(PassiveLiquidWork {
        step,
        exterior_work,
        stored_change,
        resistance_loss,
        residual,
        residue_bound: bound,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::f64::consts::LN_2;

    fn pa(x: f64) -> GaugePressurePa {
        GaugePressurePa::from_pa(x).unwrap()
    }

    fn ms(x: u64) -> StepMs {
        StepMs::from_millis(x).unwrap()
    }

    #[test]
    fn zero_drive_storage_change_equals_negative_resistance_loss() {
        let mut pair = ClosedCompliantPair::new(75.0, 25.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let phase = advance_passive_liquid_work(&mut pair, ms(1000), pa(0.0), pa(0.0)).unwrap();
        assert_eq!(pair.amounts_ml(), [62.5, 37.5]);
        assert_eq!(phase.exterior_work, [0.0; 2]);
        assert_eq!(phase.stored_change, -468.75);
        assert_eq!(phase.resistance_loss, 468.75);
        assert_eq!(phase.residual, 0.0);
    }

    #[test]
    fn gauge_offset_changes_work_but_not_the_verified_native_trajectory() {
        let mut audited = ClosedCompliantPair::new(75.0, 25.0, 1.0, 1.0, LN_2 / 2.0).unwrap();
        let mut plain = audited;
        let phase =
            advance_passive_liquid_work(&mut audited, ms(1000), pa(-40.0), pa(20.0)).unwrap();
        assert_eq!(
            phase.step,
            plain.advance(ms(1000), pa(-40.0), pa(20.0)).unwrap()
        );
        assert_eq!(audited, plain);
        assert_eq!(phase.exterior_work, [100.0, 50.0]);
        assert_eq!(phase.stored_change, 131.25);
        assert_eq!(phase.resistance_loss, 18.75);
        assert_eq!(phase.residual, 0.0);
    }

    #[test]
    fn an_unresolved_tiny_transfer_keeps_original_storage_and_clock() {
        let mut pair = ClosedCompliantPair::new(75.0, 25.0, 1e12, 1e12, 1e-12).unwrap();
        let before = pair;
        assert_eq!(
            advance_passive_liquid_work(&mut pair, ms(1), pa(0.0), pa(0.0)),
            Err(PassiveLiquidWorkError::UnresolvedTransfer)
        );
        assert_eq!(pair, before);
    }
}
