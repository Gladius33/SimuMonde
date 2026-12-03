use super::ImportedLegacyEconomy;
use crate::food_queue::{
    EastMarketStaffCycle, FoodError, FoodMarket, MarketBranch, MarketPeriodCheckpoint,
    MarketPeriodRuntime, MarketPeriodState, WholesaleSupplier,
};
use crate::wage::{ArrearsAccount, Firm, claim_index::PayrollSettlement};

/// Explicit market-local baseline: v3 has global counters, not a local
/// ledger sequence for each market. Choose a fresh local baseline or supply
/// externally established local counters. This adapter does not pick one.
#[derive(Debug, Clone, Copy)]
pub struct LegacyMarketCounters {
    pub sales: u64,
    pub wages_paid: u64,
    pub ledger_seq: u64,
}

/// Additional v3 work inputs for a market slice, kept separate from treasury
/// and cash extraction. Time inputs are integral seconds; the caller must
/// reject fractional JSON values rather than rounding. Remainders are the
/// selected debtor's already-extracted column (unlisted sparse rows are 0).
#[derive(Debug, Clone, Copy)]
pub struct LegacyMarketContinuation<'a> {
    pub last_economy_at: u64,
    pub saved_time: u64,
    pub jobs: &'a [u8],
    pub employers: &'a [u8],
    pub work_seconds: &'a [f32],
    pub working: &'a [bool],
    pub debtor_remainders: &'a [f64],
    pub debtor_cursor: usize,
    pub debtor_liquidating: bool,
    pub counters: LegacyMarketCounters,
}

impl ImportedLegacyEconomy {
    /// Start one owned market period runtime from this legacy projection.
    /// The farm is the supplier, and all indexed debts keep their owner,
    /// including claims against the other market or a former employer.
    /// The remainder of the legacy world stays outside this slice.
    pub fn start_market(
        &self,
        branch: MarketBranch,
        input: LegacyMarketContinuation<'_>,
    ) -> Result<MarketPeriodRuntime, FoodError> {
        let n = self.wallets.len();
        if [
            input.jobs.len(),
            input.employers.len(),
            input.work_seconds.len(),
            input.working.len(),
            input.debtor_remainders.len(),
        ]
        .into_iter()
        .any(|len| len != n)
            || input.counters.sales > self.global_sales
            || input.counters.wages_paid > self.global_wages_paid
            || input.counters.ledger_seq > self.global_ledger_seq
        {
            return Err(FoodError);
        }
        let market = match branch {
            MarketBranch::Central => self.central,
            MarketBranch::East => self.east.ok_or(FoodError)?,
        };
        let clock = EastMarketStaffCycle::from_phase(input.last_economy_at, input.saved_time)?;
        let firm = branch.firm();
        let mut assignments = Vec::with_capacity(n);
        let mut credits = Vec::with_capacity(n);
        for ((&job, &employer), &credit) in input
            .jobs
            .iter()
            .zip(input.employers)
            .zip(input.work_seconds)
        {
            let assignment = match (job, employer) {
                (0, 0) => None,
                (1, 1) | (4, 4) => Some(Firm::Farm),
                (2, 2) => Some(Firm::Clinic),
                (3, 3) => Some(Firm::Market),
                (3, 5) if self.east.is_some() => Some(Firm::EastMarket),
                _ => return Err(FoodError),
            };
            assignments.push(assignment);
            // Do not move another debtor's completed work into this firm's
            // closure column. East staffing independently sees active work.
            credits.push(if assignment == Some(firm) {
                credit
            } else {
                0.0
            });
        }

        MarketPeriodRuntime::from_checkpoint(MarketPeriodCheckpoint {
            state: MarketPeriodState {
                branch,
                clock,
                market: FoodMarket {
                    cash: market.cash,
                    stock: market.stock,
                    price: market.price,
                    ledger_seq: input.counters.ledger_seq,
                    sales: input.counters.sales,
                },
                supplier: WholesaleSupplier {
                    cash: self.farm_cash,
                    stock: self.farm_stock,
                },
                debtor: PayrollSettlement {
                    firm,
                    account: ArrearsAccount {
                        cash: market.cash,
                        wages_paid: input.counters.wages_paid,
                        ledger_seq: input.counters.ledger_seq,
                        cursor: input.debtor_cursor,
                    },
                    liquidating: input.debtor_liquidating,
                },
                wallets: self.wallets.clone(),
                assignments,
                east_work_seconds: input.work_seconds.to_vec(),
                east_working: input.working.to_vec(),
                credits,
                remainders: input.debtor_remainders.to_vec(),
            },
            claims: self.claims.snapshot().collect(),
        })
    }
}
