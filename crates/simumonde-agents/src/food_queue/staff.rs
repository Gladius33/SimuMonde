use crate::MAX_AGENTS;
use crate::food_queue::FoodError;
use crate::wage::Firm;

const SECONDS_PER_PERIOD: u64 = 300;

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
    validate_staff(policy.release_limit, assignments, work_seconds, working)?;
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

fn validate_staff(
    release_limit: usize,
    assignments: &[Option<Firm>],
    work_seconds: &[f32],
    working: &[bool],
) -> Result<(), FoodError> {
    if assignments.len() > MAX_AGENTS
        || work_seconds.len() != assignments.len()
        || working.len() != assignments.len()
        || !(1..=1000).contains(&release_limit)
        || work_seconds.iter().any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(FoodError);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarketOperatingState {
    pub east: MarketAvailability,
    pub central: MarketAvailability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarketStaffAdvance {
    pub periods: u32,
    pub skipped_periods: u64,
    pub released: Vec<usize>,
}

/// Clocked staffing slice of the economy. It owns 300-second period
/// consumption, but not sales, budgets, demands or the wider World loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EastMarketStaffCycle {
    last_period: u64,
    observed_through: u64,
}

impl EastMarketStaffCycle {
    pub fn new(start_seconds: u64) -> Self {
        Self {
            last_period: start_seconds,
            observed_through: start_seconds,
        }
    }

    pub fn last_period(&self) -> u64 {
        self.last_period
    }

    pub(super) fn phase(&self) -> (u64, u64) {
        (self.last_period, self.observed_through)
    }

    pub(super) fn from_phase(last_period: u64, observed_through: u64) -> Result<Self, FoodError> {
        if observed_through.checked_sub(last_period).ok_or(FoodError)? >= SECONDS_PER_PERIOD {
            return Err(FoodError);
        }
        Ok(Self {
            last_period,
            observed_through,
        })
    }

    /// Consume elapsed complete periods and release at most one eligible
    /// worker per period. Policy and activity inputs describe the whole
    /// interval up to this observation. After 64 processed periods, excess
    /// backlog is reported and skipped, with the clock rebased to now.
    pub fn advance(
        &mut self,
        now_seconds: u64,
        markets: MarketOperatingState,
        assignments: &mut [Option<Firm>],
        work_seconds: &[f32],
        working: &[bool],
    ) -> Result<MarketStaffAdvance, FoodError> {
        const MAX_CATCH_UP: u64 = 64;
        if now_seconds < self.observed_through {
            return Err(FoodError);
        }
        let due = (now_seconds - self.last_period) / SECONDS_PER_PERIOD;
        let periods = due.min(MAX_CATCH_UP);
        let skipped_periods = due - periods;
        let released = if periods == 0 {
            validate_staff(1, assignments, work_seconds, working)?;
            Vec::new()
        } else {
            // With fixed eligibility, taking the first N ready slots is
            // equivalent to N repetitions of the one-per-boundary rule.
            release_east_market_workers(
                EastMarketStaffing {
                    east: markets.east,
                    central: markets.central,
                    release_limit: periods as usize,
                },
                assignments,
                work_seconds,
                working,
            )?
        };

        self.observed_through = now_seconds;
        self.last_period = if skipped_periods > 0 {
            now_seconds
        } else {
            self.last_period + periods * SECONDS_PER_PERIOD
        };
        Ok(MarketStaffAdvance {
            periods: periods as u32,
            skipped_periods,
            released,
        })
    }
}
