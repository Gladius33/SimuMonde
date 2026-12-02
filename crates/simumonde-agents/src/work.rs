//! Conservative historical work-time accounting, without cash mutation.

#[derive(Debug, Clone, Copy)]
pub struct WorkFrame {
    pub at_destination: bool,
    pub working: bool,
    pub employed: bool,
    pub workplace_open: bool,
    pub previous_working: bool,
    pub unchanged_goal: bool,
    pub inside_workplace: bool,
    pub goal_inside_workplace: bool,
    pub previous_arrived: bool,
    pub previous_inside_workplace: bool,
    pub elapsed: f64,
    pub direct_arrival_seconds: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkCredit {
    pub remaining: f32,
    pub periods: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkError;

/// Compute completed 1200-second periods; the economy owner pays wages and
/// produces goods. Preserve the reference Float32Array rounding before division.
pub fn accrue_work(previous: f32, f: WorkFrame) -> Result<WorkCredit, WorkError> {
    if !previous.is_finite()
        || !(0.0..1200.0).contains(&previous)
        || !f.elapsed.is_finite()
        || !(0.0..=86_400.0).contains(&f.elapsed)
        || !f.direct_arrival_seconds.is_finite()
        || !(0.0..=f.elapsed).contains(&f.direct_arrival_seconds)
    {
        return Err(WorkError);
    }
    let mut remaining = previous;
    if !(f.at_destination && f.working && f.employed && f.workplace_open) {
        return Ok(WorkCredit {
            remaining,
            periods: 0,
        });
    }
    if f.previous_working && f.unchanged_goal && f.inside_workplace && f.goal_inside_workplace {
        let credit = if f.direct_arrival_seconds > 0.0 {
            f.direct_arrival_seconds
        } else if f.previous_arrived && f.previous_inside_workplace {
            f.elapsed
        } else {
            0.0
        };
        remaining = (f64::from(remaining) + credit) as f32;
    }
    let periods = (f64::from(remaining) / 1200.0).floor() as u32;
    if periods > 0 {
        remaining %= 1200.0;
    }
    Ok(WorkCredit { remaining, periods })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> WorkFrame {
        WorkFrame {
            at_destination: true,
            working: true,
            employed: true,
            workplace_open: true,
            previous_working: true,
            unchanged_goal: true,
            inside_workplace: true,
            goal_inside_workplace: true,
            previous_arrived: true,
            previous_inside_workplace: true,
            elapsed: 2400.0,
            direct_arrival_seconds: 0.0,
        }
    }

    #[test]
    fn historical_work_periods_and_direct_arrival() {
        let f = frame();
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1100.0,
                periods: 2
            })
        );
        let f = WorkFrame {
            previous_arrived: false,
            direct_arrival_seconds: 2350.0,
            ..f
        };
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1050.0,
                periods: 2
            })
        );
        let f = WorkFrame {
            previous_working: false,
            ..f
        };
        assert_eq!(
            accrue_work(1100.0, f),
            Ok(WorkCredit {
                remaining: 1100.0,
                periods: 0
            })
        );
    }

    #[test]
    fn exact_historical_work_credit_trace() {
        let mut cases = 0;
        for row in include_str!("../../../fixtures/work-credit-v0.4.126.tsv")
            .lines()
            .skip(1)
        {
            let fields: Vec<_> = row.split('\t').collect();
            let v: Vec<f64> = fields[1..].iter().map(|s| s.parse().unwrap()).collect();
            assert_eq!(v.len(), 10);
            let f = WorkFrame {
                elapsed: v[1],
                direct_arrival_seconds: v[2],
                at_destination: v[3] != 0.0,
                inside_workplace: v[4] != 0.0,
                goal_inside_workplace: v[5] != 0.0,
                previous_arrived: v[6] != 0.0,
                previous_inside_workplace: v[7] != 0.0,
                ..frame()
            };
            let credit = accrue_work(v[0] as f32, f).unwrap();
            assert_eq!(credit.remaining.to_bits(), v[8] as u32, "{}", fields[0]);
            assert_eq!(credit.periods, v[9] as u32, "{}", fields[0]);
            cases += 1;
        }
        assert_eq!(cases, 7);
    }

    #[test]
    fn closure_and_invalid_elapsed_do_not_accrue() {
        let f = WorkFrame {
            workplace_open: false,
            ..frame()
        };
        assert_eq!(
            accrue_work(1199.0, f),
            Ok(WorkCredit {
                remaining: 1199.0,
                periods: 0
            })
        );
        let f = WorkFrame {
            direct_arrival_seconds: 2401.0,
            ..frame()
        };
        assert_eq!(accrue_work(1199.0, f), Err(WorkError));
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WorkUpdate {
    pub slot: usize,
    pub frame: WorkFrame,
}

/// Stage a sparse, deterministic work-credit batch. The caller publishes
/// production and wages separately; no economic side effect occurs here.
/// Duplicate slots are rejected rather than crediting one worker twice.
pub fn accrue_batch(
    credits: &mut [f32],
    updates: &[WorkUpdate],
) -> Result<Vec<WorkCredit>, WorkError> {
    if credits.len() > crate::MAX_AGENTS || updates.len() > credits.len() {
        return Err(WorkError);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut staged = Vec::with_capacity(updates.len());
    for update in updates {
        if !seen.insert(update.slot) {
            return Err(WorkError);
        }
        let previous = *credits.get(update.slot).ok_or(WorkError)?;
        staged.push(accrue_work(previous, update.frame)?);
    }
    for (update, credit) in updates.iter().zip(&staged) {
        credits[update.slot] = credit.remaining;
    }
    Ok(staged)
}

#[cfg(test)]
mod batch_tests {
    use super::*;

    fn frame() -> WorkFrame {
        WorkFrame {
            at_destination: true,
            working: true,
            employed: true,
            workplace_open: true,
            previous_working: true,
            unchanged_goal: true,
            inside_workplace: true,
            goal_inside_workplace: true,
            previous_arrived: true,
            previous_inside_workplace: true,
            elapsed: 2400.0,
            direct_arrival_seconds: 0.0,
        }
    }

    #[test]
    fn sparse_batch_preserves_order_and_untouched_columns() {
        let mut credits = [1100.0, 50.0, 100.0];
        let updates = [
            WorkUpdate {
                slot: 2,
                frame: frame(),
            },
            WorkUpdate {
                slot: 0,
                frame: WorkFrame {
                    elapsed: 150.0,
                    ..frame()
                },
            },
        ];
        let result = accrue_batch(&mut credits, &updates).unwrap();
        assert_eq!(result[0].periods, 2);
        assert_eq!(result[1].periods, 1);
        assert_eq!(credits, [50.0, 50.0, 100.0]);
    }

    #[test]
    fn duplicate_and_invalid_slots_do_not_publish_any_credit() {
        let mut credits = [1100.0, 50.0];
        let valid = WorkUpdate {
            slot: 0,
            frame: WorkFrame {
                elapsed: 150.0,
                ..frame()
            },
        };
        let before = credits;
        assert_eq!(accrue_batch(&mut credits, &[valid, valid]), Err(WorkError));
        assert_eq!(credits, before);
        let invalid = WorkUpdate { slot: 2, ..valid };
        assert_eq!(
            accrue_batch(&mut credits, &[valid, invalid]),
            Err(WorkError)
        );
        assert_eq!(credits, before);
    }
}

const FARM_STOCK_LIMIT: u64 = 20_000;
const MAX_PRODUCTION: u64 = 9_007_199_254_740_991;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarmProduction {
    pub stock: u64,
    pub produced: u64,
}

impl FarmProduction {
    /// Match the legacy numerical boundary, including noninteger inputs.
    pub fn produce(&mut self, quantity: f64, open: bool) -> Result<u64, WorkError> {
        if !quantity.is_finite()
            || quantity < 0.0
            || quantity > MAX_PRODUCTION as f64
            || quantity.fract() != 0.0
            || self.stock > FARM_STOCK_LIMIT
            || self.produced > MAX_PRODUCTION
        {
            return Err(WorkError);
        }
        if !open {
            return Ok(0);
        }
        let accepted = (quantity as u64)
            .min(FARM_STOCK_LIMIT - self.stock)
            .min(MAX_PRODUCTION - self.produced);
        self.stock += accepted;
        self.produced += accepted;
        Ok(accepted)
    }

    /// The reference periodic economy produces 1..300 units before stock limits.
    pub fn periodic(
        &mut self,
        farmers: u32,
        yield_factor: f64,
        open: bool,
    ) -> Result<u64, WorkError> {
        if !yield_factor.is_finite() || yield_factor < 0.0 {
            return Err(WorkError);
        }
        let raw = (1.0 + f64::from(farmers) / 80.0) * yield_factor;
        self.produce(raw.round().clamp(1.0, 300.0), open)
    }

    /// Stage work credit and the associated production together.
    pub fn credit_and_produce(
        &mut self,
        previous: f32,
        frame: WorkFrame,
    ) -> Result<(WorkCredit, u64), WorkError> {
        let credit = accrue_work(previous, frame)?;
        let produced = self.produce(f64::from(credit.periods), frame.workplace_open)?;
        Ok((credit, produced))
    }
}

#[cfg(test)]
mod production_tests {
    use super::*;

    #[test]
    fn historical_production_limits_and_rejection() {
        let mut p = FarmProduction {
            stock: 19_999,
            produced: 0,
        };
        assert_eq!(p.produce(5.0, true), Ok(1));
        assert_eq!(p.stock, 20_000);
        assert_eq!(p.produced, 1);
        let before = p;
        for q in [-1.0, f64::NAN, f64::INFINITY, 0.5, 9_007_199_254_740_992.0] {
            assert_eq!(p.produce(q, true), Err(WorkError));
            assert_eq!(p, before);
        }
        p.stock = 0;
        p.produced = MAX_PRODUCTION - 1;
        assert_eq!(p.produce(5.0, true), Ok(1));
        assert_eq!(p.produce(5.0, true), Ok(0));
    }

    #[test]
    fn periodic_formula_and_closure() {
        let mut p = FarmProduction {
            stock: 0,
            produced: 0,
        };
        assert_eq!(p.periodic(80, 2.5, true), Ok(5));
        assert_eq!(p.periodic(0, 0.0, true), Ok(1));
        assert_eq!(p.periodic(80_000, 10.0, true), Ok(300));
        let before = p;
        assert_eq!(p.periodic(80, 2.5, false), Ok(0));
        assert_eq!(p, before);
    }
}

/// Compose sparse worker credits and farm output as one atomic transaction.
impl FarmProduction {
    pub fn credit_batch_and_produce(
        &mut self,
        credits: &mut [f32],
        updates: &[WorkUpdate],
    ) -> Result<Vec<(WorkCredit, u64)>, WorkError> {
        let mut seen = std::collections::BTreeSet::new();
        if credits.len() > crate::MAX_AGENTS || updates.len() > credits.len() {
            return Err(WorkError);
        }
        let mut staged = *self;
        let mut results = Vec::with_capacity(updates.len());
        for update in updates {
            if !seen.insert(update.slot) {
                return Err(WorkError);
            }
            let previous = *credits.get(update.slot).ok_or(WorkError)?;
            results.push(staged.credit_and_produce(previous, update.frame)?);
        }
        for (update, (credit, _)) in updates.iter().zip(&results) {
            credits[update.slot] = credit.remaining;
        }
        *self = staged;
        Ok(results)
    }
}

#[cfg(test)]
mod farm_batch_tests {
    use super::*;

    fn frame() -> WorkFrame {
        WorkFrame {
            at_destination: true,
            working: true,
            employed: true,
            workplace_open: true,
            previous_working: true,
            unchanged_goal: true,
            inside_workplace: true,
            goal_inside_workplace: true,
            previous_arrived: true,
            previous_inside_workplace: true,
            elapsed: 1200.0,
            direct_arrival_seconds: 0.0,
        }
    }

    #[test]
    fn shared_stock_ceiling_and_late_error_rollback() {
        let mut farm = FarmProduction {
            stock: 19_999,
            produced: 0,
        };
        let mut credits = [10.0, 20.0];
        let first = WorkUpdate {
            slot: 0,
            frame: frame(),
        };
        let second = WorkUpdate {
            slot: 1,
            frame: frame(),
        };
        let before = farm;
        let bad = WorkUpdate { slot: 2, ..second };
        assert_eq!(
            farm.credit_batch_and_produce(&mut credits, &[first, bad]),
            Err(WorkError)
        );
        assert_eq!(farm, before);
        assert_eq!(
            farm.credit_batch_and_produce(&mut credits, &[first, first]),
            Err(WorkError)
        );
        assert_eq!(farm, before);
        assert_eq!(credits, [10.0, 20.0]);
        let result = farm
            .credit_batch_and_produce(&mut credits, &[first, second])
            .unwrap();
        assert_eq!(result[0].1, 1);
        assert_eq!(result[1].1, 0);
        assert_eq!(farm.stock, 20_000);
        assert_eq!(farm.produced, 1);
        assert_eq!(credits, [10.0, 20.0]);
    }
}

/** Restore the complete work-credit column without publishing malformed data. */
pub fn restore_work_credits(credits: &mut [f32], saved: &[f32]) -> Result<(), WorkError> {
    if credits.len() != saved.len()
        || saved.len() > crate::MAX_AGENTS
        || saved.iter().any(|v| !(0.0..1200.0).contains(v))
    {
        return Err(WorkError);
    }
    credits.copy_from_slice(saved);
    Ok(())
}

#[cfg(test)]
mod restore_tests {
    use super::*;

    #[test]
    fn invalid_checkpoint_does_not_replace_any_credit() {
        let mut credits = [10.0, 20.0];
        for saved in [[30.0, f32::NAN], [30.0, 1200.0], [30.0, -1.0]] {
            assert_eq!(restore_work_credits(&mut credits, &saved), Err(WorkError));
            assert_eq!(credits, [10.0, 20.0]);
        }
        assert_eq!(restore_work_credits(&mut credits, &[30.0]), Err(WorkError));
        assert_eq!(restore_work_credits(&mut credits, &[30.0, 1199.0]), Ok(()));
        assert_eq!(credits, [30.0, 1199.0]);
    }
}

#[cfg(test)]
mod farm_bound_tests {
    use super::*;

    #[test]
    fn oversized_population_is_rejected_even_without_updates() {
        let mut farm = FarmProduction {
            stock: 0,
            produced: 0,
        };
        let mut credits = vec![0.0; crate::MAX_AGENTS + 1];
        assert_eq!(
            farm.credit_batch_and_produce(&mut credits, &[]),
            Err(WorkError)
        );
        assert_eq!(farm.stock, 0);
    }
}

#[cfg(test)]
mod credit_limit_tests {
    use super::*;

    #[test]
    fn oversized_population_is_rejected_even_without_updates() {
        let mut credits = vec![0.0; crate::MAX_AGENTS + 1];
        assert_eq!(accrue_batch(&mut credits, &[]), Err(WorkError));
        assert!(credits.iter().all(|&v| v == 0.0));
    }
}
