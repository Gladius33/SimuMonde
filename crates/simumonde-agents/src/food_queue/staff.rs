use crate::MAX_AGENTS;
use crate::food_queue::FoodError;
use crate::wage::Firm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarketAvailability {
    Absent,
    Open,
    Closed,
}

#[derive(Debug, Clone, Copy)]
pub struct EastMarketStaffing {
    pub east: MarketAvailability,
    pub central: MarketAvailability,
    pub release_limit: usize,
}

/// Reassign idle east-market staff to the central market, in ascending
/// population order. Administrative debt stays with the original employer:
/// this operation has no access to the wage index, accounts or wallets.
/// Callers still own activity, movement and the higher-level economic cycle.
pub fn release_east_market_workers(
    policy: EastMarketStaffing,
    assignments: &mut [Option<Firm>],
    work_seconds: &[f32],
    working: &[bool],
) -> Result<Vec<usize>, FoodError> {
    if assignments.len() > MAX_AGENTS
        || work_seconds.len() != assignments.len()
        || working.len() != assignments.len()
        || !(1..=1000).contains(&policy.release_limit)
        || work_seconds.iter().any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(FoodError);
    }
    if policy.east != MarketAvailability::Closed || policy.central != MarketAvailability::Open {
        return Ok(Vec::new());
    }
    let released: Vec<_> = assignments
        .iter()
        .enumerate()
        .filter_map(|(slot, &assignment)| {
            (assignment == Some(Firm::EastMarket) && work_seconds[slot] == 0.0 && !working[slot])
                .then_some(slot)
        })
        .take(policy.release_limit)
        .collect();
    for &slot in &released {
        assignments[slot] = Some(Firm::Market);
    }
    Ok(released)
}
